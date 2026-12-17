//! A box's conversation (Act 6), typed: its hook records a page at a time, the next record or
//! program state after a point, and typing into its terminal. The chat lane builds on these;
//! nothing calls them yet.

use super::{Api, ApiError, Result};
use crate::client::Operation;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// One `HarnessHookLog`.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct HookRecord {
    pub id: String,
    /// The harness's own name for the event.
    pub event: String,
    /// The name every harness shares (`UserPromptSubmit`, `Stop`…), when it has one.
    #[serde(default)]
    pub canonical_event: Option<String>,
    /// Whole seconds only: order a page as the server sent it, not by this.
    pub created_at: String,
    #[serde(default)]
    pub terminal_id: Option<String>,
    #[serde(default)]
    pub provider: Option<String>,
    #[serde(default)]
    pub payload: Value,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct HookPage {
    #[serde(default)]
    pub hooks: Vec<HookRecord>,
}

/// Which page of hook records: `limit` at most 200, `since`/`until` inclusive (whole seconds),
/// `order` `asc` or `desc` (oldest first after `since`, else newest first).
#[derive(Clone, Debug, Default)]
pub struct HookQuery {
    pub terminal: Option<String>,
    pub since: Option<String>,
    pub until: Option<String>,
    pub order: Option<&'static str>,
    pub limit: Option<u32>,
}

/// What a wait ended on.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Waited {
    /// `hook`, `program` or `timeout`.
    pub reason: String,
    #[serde(default)]
    pub hook: Option<HookRecord>,
    #[serde(default)]
    pub program_status: Option<Value>,
    /// Where the next wait continues from (nanoseconds: the true order).
    pub resume_after: String,
}

/// One thing typed into a terminal.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Input {
    Text(String),
    /// A key by name: `Enter`, `Escape`.
    Key(String),
}

impl Input {
    fn wire(&self) -> Value {
        match self {
            Input::Text(text) => json!({ "text": text }),
            Input::Key(key) => json!({ "key": key }),
        }
    }
}

/// Where the typing went in: a wait from here sees what it caused.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Typed {
    pub resume_after: String,
}

impl Api {
    /// A page of the box's hook records.
    pub fn hooks(&self, box_id: &str, query: &HookQuery) -> Result<HookPage> {
        let mut request = self.request(Operation::HarnessHooks).sandbox(box_id);
        request.exec_id = query.terminal.clone();
        request.payload = Some(json!({
            "since": query.since, "until": query.until, "order": query.order, "limit": query.limit,
        }));
        self.fetch(request)
    }

    /// Waits up to `seconds` (at most 60) on terminal `exec` for the next hook record named in
    /// `hooks`, or program state named in `states`, after `after`. States go on the wire as
    /// `{state}` objects, as the recordings sent them. An empty `hooks` with `states` was never
    /// recorded: whether the server reads it as "no hooks" is unverified.
    pub fn wait(
        &self,
        box_id: &str,
        exec: &str,
        after: Option<&str>,
        hooks: &[&str],
        states: &[&str],
        seconds: u64,
    ) -> Result<Waited> {
        let mut request = self.request(Operation::HookWait).sandbox(box_id).exec(exec);
        let mut until = json!({ "hookEvents": hooks });
        if !states.is_empty() {
            until["programStates"] = states.iter().map(|state| json!({ "state": state })).collect();
        }
        if let Some(after) = after {
            until["after"] = json!(after);
        }
        request.payload = Some(json!({ "until": until, "timeoutSeconds": seconds }));
        self.fetch(request)
    }

    /// Types `input` into terminal `exec`, in one call. A 409 says the terminal is closed (and a
    /// stopped box is started by it: send only to a running one).
    pub fn input(&self, box_id: &str, exec: &str, input: &[Input]) -> Result<Typed> {
        let mut request = self.request(Operation::ExecInput).sandbox(box_id).exec(exec);
        request.payload = Some(json!({ "input": input.iter().map(Input::wire).collect::<Vec<_>>() }));
        self.fetch(request).map_err(|e| if e.status() == Some(409) { e.closed() } else { e })
    }
}

impl ApiError {
    /// A 409 to typing: the terminal has ended.
    fn closed(self) -> ApiError {
        let mut error = self;
        error.error.message = "The terminal is closed.".into();
        error
    }
}
