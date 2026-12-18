//! A recorded conversation played back instead of a server. Each recording under
//! `tests/fixtures/act6/<area>/` was made against a real box and scrubbed (its README says how). It
//! holds every `/wait` and `/input` call with its answer, and so every hook record the box made, in
//! the order the server recorded them.
//!
//! The replay answers the conversation's operations from it, so the code that reads them runs as
//! it would live: `harness-hooks` as a page, `/wait` as the next answer after a point, `/input` as
//! the recorded answers in turn. Order is the server's true order (each `/wait`'s nanosecond
//! `resumeAfter`), never `createdAt` (whole seconds) then `id` (random). The demo serves the same
//! recordings, and tests use [`ReplayClient`] as a transport.

use super::api::conversation::hooks_query;
use super::{Client, ClientError, Operation, Request, Result};
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

/// The recording the demo's manager plays: Claude Code, history and a turn with a tool call.
pub const DEMO_CHAT: &str = include_str!("../../tests/fixtures/act6/chat/claude/reading.json");

/// One recording, parsed.
#[derive(Clone, Debug)]
pub struct Recording {
    /// Every hook record, in recorded order.
    hooks: Vec<Value>,
    /// Every `/wait` answer that wasn't a time-out, by its `resumeAfter`, in recorded order.
    waits: Vec<(Instant, Value)>,
    /// Every `/wait` request body, as sent (each `"*"` written out).
    wait_requests: Vec<Value>,
    /// Every `/wait` the server refused (a stopped box's 409), status and answer, in order.
    refused_waits: Vec<(u16, Value)>,
    /// Every `/input` call's status and answer, in the order they were made.
    inputs: Vec<(u16, Value)>,
    /// Every `/screen` answer, in the order they were read.
    screens: Vec<Value>,
    /// The latest `resumeAfter` the server gave: where "now" is once the recording has played.
    end: Option<(Instant, String)>,
}

/// A `resumeAfter`: whole seconds since 2000-01-01 and nanoseconds, compared as numbers so that
/// `…25.43Z` and `…25.430125494Z` order as the server meant.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Instant(i64, u32);

impl Instant {
    pub fn parse(text: &str) -> Option<Instant> {
        let at = chrono::DateTime::parse_from_rfc3339(text).ok()?;
        Some(Instant(at.timestamp(), at.timestamp_subsec_nanos()))
    }
}

impl Recording {
    /// A recording's JSON (`{hookEvents, programStates, segments: [{steps}]}`). A `/wait` request's
    /// `"*"` stands for the file's whole `hookEvents` or `programStates` list. The hook records are
    /// the ones the `/wait` answers carried, in their true order (the box's identity couldn't read
    /// a `harness-hooks` page, so walking `/wait` from before the box existed is how they were read).
    pub fn parse(text: &str) -> Result<Recording> {
        let fail = |e: String| ClientError::new(format!("recording: {e}"));
        let file: Value = serde_json::from_str(text).map_err(|e| fail(e.to_string()))?;
        let mut waits = Vec::new();
        let mut wait_requests = Vec::new();
        let mut refused_waits = Vec::new();
        let mut inputs = Vec::new();
        let mut screens = Vec::new();
        let mut end: Option<(Instant, String)> = None;
        let steps = file["segments"].as_array().into_iter().flatten().flat_map(|s| s["steps"].as_array()).flatten();
        for step in steps.filter(|s| s["kind"] == "http") {
            let path = step["path"].as_str().unwrap_or_default();
            let status = step["status"].as_u64().unwrap_or(0) as u16;
            let resume = step["response"]["resumeAfter"].as_str();
            if let Some((at, text)) = resume.and_then(|t| Some((Instant::parse(t)?, t)))
                && end.as_ref().is_none_or(|(latest, _)| at > *latest)
            {
                end = Some((at, text.to_owned()));
            }
            if path.ends_with("/screen") && status == 200 {
                screens.push(step["response"].clone());
            } else if path.ends_with("/input") {
                inputs.push((status, step["response"].clone()));
            } else if path.ends_with("/wait") {
                let mut request = step["request"].clone();
                for list in ["hookEvents", "programStates"] {
                    if request["until"][list] == "*" {
                        let whole = file[list].as_array().ok_or_else(|| fail(format!("no {list} for \"*\"")))?;
                        request["until"][list] = Value::Array(whole.clone());
                    }
                }
                wait_requests.push(request);
                if status != 200 {
                    refused_waits.push((status, step["response"].clone()));
                } else if step["response"]["reason"] != "timeout" {
                    let Some(at) = step["response"]["resumeAfter"].as_str().and_then(Instant::parse) else { continue };
                    if !waits.iter().any(|(seen, _)| *seen == at) {
                        waits.push((at, step["response"].clone()));
                    }
                }
            }
        }
        waits.sort_by_key(|(at, _)| *at);
        let hooks = waits.iter().filter(|(_, a)| a["reason"] == "hook").map(|(_, a)| a["hook"].clone()).collect();
        Ok(Recording { hooks, waits, wait_requests, refused_waits, inputs, screens, end })
    }

    /// Every `/wait` request body in the recording, in the order it was sent.
    pub fn wait_requests(&self) -> &[Value] {
        &self.wait_requests
    }

    /// The hook records in recorded order.
    pub fn hooks(&self) -> &[Value] {
        &self.hooks
    }

    /// A `harness-hooks` page: `since` and `until` inclusive by `createdAt` (whole seconds, as the
    /// server compares them), `order` `asc` or `desc` (the default), at most `limit`. Records
    /// within a second keep their recorded order (reversed for `desc`).
    pub fn page(
        &self,
        terminal: Option<&str>,
        since: Option<&str>,
        until: Option<&str>,
        order: &str,
        limit: usize,
    ) -> Value {
        let second = |text: &str| chrono::DateTime::parse_from_rfc3339(text).ok().map(|t| t.timestamp());
        let (since, until) = (since.and_then(second), until.and_then(second));
        let mut hooks: Vec<&Value> = self
            .hooks
            .iter()
            .filter(|h| terminal.is_none_or(|t| h["terminalId"] == t))
            .filter(|h| {
                let at = h["createdAt"].as_str().and_then(second);
                since.is_none_or(|s| at.is_some_and(|a| a >= s)) && until.is_none_or(|u| at.is_some_and(|a| a <= u))
            })
            .collect();
        if order != "asc" {
            hooks.reverse();
        }
        hooks.truncate(limit);
        json!({ "hooks": hooks })
    }

    /// The `/wait` answer for `until: {after, hookEvents, programStates}`: the first recorded
    /// answer after `after` that it waits for, else a time-out. A time-out resumes at `after`, or,
    /// with no `after`, at the recording's end (a real server always answers with a cursor). With
    /// no `after` the whole recording is waited on; an `after` that isn't a time is refused.
    pub fn wait(&self, until: &Value) -> Result<Value> {
        let after = match &until["after"] {
            Value::Null => None,
            text => Some(
                text.as_str()
                    .and_then(Instant::parse)
                    .ok_or_else(|| ClientError::from_status(400, format!("until.after is not a time: {text}")))?,
            ),
        };
        let named =
            |list: &str, value: &Value| until[list].as_array().is_some_and(|names| names.iter().any(|n| n == value));
        let found =
            self.waits.iter().filter(|(at, _)| after.is_none_or(|after| *at > after)).map(|(_, answer)| answer).find(
                |answer| match answer["reason"].as_str() {
                    Some("hook") => {
                        named("hookEvents", &answer["hook"]["canonicalEvent"])
                            || named("hookEvents", &answer["hook"]["event"])
                    }
                    Some("program") => named("programStates", &json!({"state": answer["programStatus"]["state"]})),
                    _ => false,
                },
            );
        Ok(match found {
            Some(answer) => answer.clone(),
            None if after.is_some() => json!({"reason": "timeout", "resumeAfter": until["after"]}),
            None => json!({"reason": "timeout", "resumeAfter": self.end.as_ref().map(|(_, text)| text)}),
        })
    }

    /// The `/wait` answers the server refused (a stopped box's), in the order they were recorded.
    pub fn refused_waits(&self) -> &[(u16, Value)] {
        &self.refused_waits
    }

    /// Only the named segments of a recording's JSON, for a test that plays one part of it.
    pub fn segments(text: &str, names: &[&str]) -> Result<Recording> {
        let mut file: Value = serde_json::from_str(text).map_err(|e| ClientError::new(format!("recording: {e}")))?;
        if let Some(segments) = file["segments"].as_array_mut() {
            segments.retain(|s| s["segment"].as_str().is_some_and(|n| names.contains(&n)));
        }
        Recording::parse(&file.to_string())
    }

    /// A hook record or program state that happens after the recording (the demo's manager
    /// answering): `answer` is a `/wait` answer, `{reason, hook | programStatus, resumeAfter}`.
    /// Kept in order with the rest.
    pub fn push(&mut self, answer: Value) {
        let Some(at) = answer["resumeAfter"].as_str().and_then(Instant::parse) else { return };
        let text = answer["resumeAfter"].as_str().unwrap_or_default().to_owned();
        if answer["reason"] == "hook" {
            self.hooks.push(answer["hook"].clone());
        }
        self.waits.push((at, answer));
        self.waits.sort_by_key(|(at, _)| *at);
        if self.end.as_ref().is_none_or(|(latest, _)| at > *latest) {
            self.end = Some((at, text));
        }
    }

    /// The `/input` answers, in the order they were recorded.
    pub fn inputs(&self) -> &[(u16, Value)] {
        &self.inputs
    }

    /// The hooks as a `watch` stream would carry them after it opened: an `execs` event first,
    /// each record as a `hook` event, and a ping. The recordings hold no real frames (`watch`
    /// answered 403 to the box that made them), so the frames are made from the records.
    pub fn watch_frames(&self) -> String {
        let terminals: Vec<Value> = {
            let mut ids: Vec<&str> = self.hooks.iter().filter_map(|h| h["terminalId"].as_str()).collect();
            ids.dedup();
            ids.into_iter().map(|id| json!({"id": id, "programStatus": {"state": "working"}})).collect()
        };
        let mut out = format!("event: execs\ndata: {}\n\n", json!({ "execs": terminals }));
        for hook in &self.hooks {
            out.push_str(&format!("event: hook\ndata: {hook}\n\n"));
        }
        out.push_str(": ping\n\n");
        out
    }
}

/// A transport that answers from a [`Recording`]. Everything but the conversation's operations
/// is refused, so a test can't mistake it for a server.
pub struct ReplayClient {
    recording: Mutex<Recording>,
    /// The `/input` answers still to give.
    inputs: Mutex<VecDeque<(u16, Value)>>,
    /// The refused `/wait` answers still to give, while the box is stopped.
    refused_waits: Mutex<VecDeque<(u16, Value)>>,
    /// The `/screen` answers still to give; the last is given again once they run out.
    screens: Mutex<VecDeque<Value>>,
    /// What was typed into the terminal, each call's `input` as sent.
    typed: Mutex<Vec<Value>>,
    stopped: AtomicBool,
}

impl ReplayClient {
    pub fn new(recording: Recording) -> ReplayClient {
        let inputs = Mutex::new(recording.inputs().iter().cloned().collect());
        let refused_waits = Mutex::new(recording.refused_waits().iter().cloned().collect());
        let screens = Mutex::new(recording.screens.iter().cloned().collect());
        ReplayClient {
            recording: Mutex::new(recording),
            inputs,
            refused_waits,
            screens,
            typed: Mutex::new(Vec::new()),
            stopped: AtomicBool::new(false),
        }
    }

    /// What was typed so far: each `/input` call's `input`, in order.
    pub fn typed(&self) -> Vec<Value> {
        self.typed.lock().expect("replay lock").clone()
    }

    /// Adds what happens after the recording (see [`Recording::push`]).
    pub fn push(&self, answer: Value) {
        self.recording.lock().expect("replay lock").push(answer);
    }

    /// Plays the box as stopped: each `/wait` gives the next refusal the recording holds, until an
    /// `/input` starts the box again (as a 409 to `/input` did, in every recording that has one).
    pub fn stop(&self) {
        self.stopped.store(true, Ordering::SeqCst);
    }

    /// The answer to a conversation operation, as the server recorded it.
    pub fn answer(&self, request: &Request) -> Result<Vec<u8>> {
        let empty = json!({});
        let payload = request.payload.as_ref().unwrap_or(&empty);
        let recording = self.recording.lock().expect("replay lock");
        let body = match request.operation {
            Operation::HarnessHooks => {
                let page = hooks_query(payload);
                let terminal = request.exec_id.as_deref();
                recording.page(terminal, page.since, page.until, page.order, page.limit as usize)
            }
            Operation::HookWait if self.stopped.load(Ordering::SeqCst) => {
                let refusal = self.refused_waits.lock().expect("replay lock").pop_front();
                let (status, answer) =
                    refusal.ok_or_else(|| ClientError::new("The recording has no more refused waits."))?;
                return Err(refused(status, &answer));
            }
            Operation::HookWait => recording.wait(&payload["until"])?,
            Operation::Screen => {
                let mut screens = self.screens.lock().expect("replay lock");
                let next = if screens.len() > 1 { screens.pop_front() } else { screens.front().cloned() };
                next.ok_or_else(|| ClientError::new("The recording has no screen."))?
            }
            Operation::ExecInput => {
                self.typed.lock().expect("replay lock").push(payload["input"].clone());
                self.stopped.store(false, Ordering::SeqCst);
                let (status, answer) = self
                    .inputs
                    .lock()
                    .expect("replay lock")
                    .pop_front()
                    .ok_or_else(|| ClientError::new("The recording has no more input answers."))?;
                if status != 200 {
                    return Err(refused(status, &answer));
                }
                answer
            }
            Operation::Watch => return Ok(recording.watch_frames().into_bytes()),
            // A recording is of one box's agent terminal: the one exec it lists, running.
            Operation::Execs => {
                serde_json::json!({ "execs": [{ "id": "recorded", "status": "running", "tty": true, "primary": true }] })
            }
            other => return Err(ClientError::new(format!("{other:?} is not in the recording"))),
        };
        Ok(serde_json::to_vec(&body).expect("JSON"))
    }
}

/// A recorded refusal as the transport reports it: the answer is JSON (`{"error": …}`) or text.
fn refused(status: u16, answer: &Value) -> ClientError {
    let body = answer.as_str().map_or_else(|| serde_json::to_vec(answer).expect("JSON"), |t| t.as_bytes().to_vec());
    ClientError::answered(status, &body, || format!("HTTP {status}"))
}

impl Client for ReplayClient {
    fn perform(&self, request: &Request) -> Result<Vec<u8>> {
        self.answer(request)
    }
}

#[cfg(test)]
#[path = "replay_tests.rs"]
mod tests;
