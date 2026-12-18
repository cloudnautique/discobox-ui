//! Hook records into a conversation (SPEC §3 "Where it comes from", and the slice 1 spike).
//!
//! - **Turns.** A turn starts at a `UserPromptSubmit`. A record belongs to the newest turn with its
//!   `turn_id` (Codex) or `prompt_id` (Claude Code), else to the newest turn. Codex's memory agent
//!   shares the session: its turns (a prompt from `~/.codex/memories`, or one that starts
//!   `## Memory Writing Agent`) are dropped, whatever they interleave with.
//! - **Your message** is the prompt. A prompt that starts `<task-notification>` is a background
//!   update, never yours.
//! - **Replies.** Claude Code's `MessageDisplay` pieces, joined by `message_id` in `index` order;
//!   one reply per message. A piece can come after `Stop`. `Stop.last_assistant_message` holds
//!   only the last message: it checks or fills the last one, and is Codex's only reply.
//! - **Tool calls.** `PreToolUse` and `PostToolUse` matched by `tool_use_id`; consecutive calls are
//!   one run.
//! - **End of a turn.** `Stop`; or the program going `idle`, or the next prompt (an interrupt makes
//!   no hook): then it was stopped.

use serde_json::Value;

/// The most characters of one call's input or output that are kept.
pub const CALL_CHARS: usize = 2_000;

/// One hook record, or a program state a walk reported, with where it sits in the order.
#[derive(Clone, Debug)]
pub struct Rec {
    pub id: String,
    /// The canonical event name; `ProgramIdle` for the program going idle.
    pub event: String,
    /// Whole seconds since 1970 (`createdAt`).
    pub second: i64,
    /// Nanoseconds within the second, when a walk said where it came (the true order).
    pub nanos: Option<u32>,
    /// The order it arrived in, for records with no true order.
    pub seq: u64,
    pub payload: Value,
}

/// The program went idle: a record a walk makes from a program state.
pub const IDLE: &str = "ProgramIdle";

/// What a record says, by meaning, for ordering records of one second whose true order is unknown:
/// a prompt before its tools, tools before the reply, the reply before the end of the turn.
fn rank(event: &str) -> u8 {
    match event {
        "SessionStart" => 0,
        "UserPromptSubmit" => 1,
        "PreToolUse" => 2,
        "PermissionRequest" => 3,
        "PostToolUse" => 4,
        "MessageDisplay" => 5,
        "Notification" => 6,
        "Stop" => 7,
        IDLE => 9,
        _ => 8,
    }
}

/// Puts records in order: by second; within a second in the true order when a walk gave every
/// record of it one, else by meaning, then as they arrived. Never by id (random) alone.
pub fn order(recs: &mut [Rec]) {
    recs.sort_by_key(|r| (r.second, rank(&r.event), r.seq));
    let mut start = 0;
    while start < recs.len() {
        let second = recs[start].second;
        let end = start + recs[start..].iter().take_while(|r| r.second == second).count();
        if recs[start..end].iter().all(|r| r.nanos.is_some()) {
            recs[start..end].sort_by_key(|r| (r.nanos, r.seq));
        }
        start = end;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Your message and what answered it.
    Mine,
    /// An update the manager's agent got from its own background work.
    Background,
    /// A harness's own session (Codex's memory agent): never shown.
    Internal,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    Open,
    /// It ended with `Stop`.
    Done,
    /// The program went idle, or the next prompt came, with no `Stop`: it was interrupted.
    Stopped,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Call {
    pub id: String,
    pub tool: String,
    pub input: String,
    /// `None` while it runs.
    pub output: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Message {
    pub id: String,
    /// The pieces by index.
    parts: Vec<(u64, String)>,
    pub last: bool,
    pub second: i64,
}

impl Message {
    pub fn text(&self) -> String {
        self.parts.iter().map(|(_, delta)| delta.as_str()).collect()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Piece {
    /// A run of tool calls, keyed by its first record.
    Tools {
        key: String,
        second: i64,
        calls: Vec<Call>,
    },
    Message(Message),
}

#[derive(Clone, Debug)]
pub struct Turn {
    /// Its prompt record's id: stable while the conversation is read again.
    pub key: String,
    pub kind: Kind,
    pub prompt: String,
    pub second: i64,
    /// `turn_id` or `prompt_id`: how its other records find it.
    ids: Vec<String>,
    pub pieces: Vec<Piece>,
    /// `Stop.last_assistant_message`.
    stop: Option<String>,
    pub end: End,
    pub end_second: Option<i64>,
}

impl Turn {
    /// The replies, in order: each message's text, with the last checked or filled from `Stop`.
    pub fn replies(&self) -> Vec<(String, String, bool, i64)> {
        let mut out: Vec<(String, String, bool, i64)> = self
            .pieces
            .iter()
            .filter_map(|p| match p {
                Piece::Message(m) => Some((m.id.clone(), m.text(), !m.last && self.end == End::Open, m.second)),
                Piece::Tools { .. } => None,
            })
            .collect();
        if let Some(stop) = self.stop.as_ref().filter(|s| !s.trim().is_empty()) {
            match out.last_mut() {
                // A late last piece hasn't come yet: Stop has the whole of it.
                Some(last) if stop.starts_with(&last.1) && stop.len() > last.1.len() => last.1 = stop.clone(),
                Some(last) if last.1 == *stop || last.1.starts_with(stop.as_str()) => {}
                // The last message wasn't shown at all (Codex, or a reply after the last tool).
                _ => out.push((
                    format!("{}-stop", self.key),
                    stop.clone(),
                    false,
                    self.end_second.unwrap_or(self.second),
                )),
            }
        }
        out
    }

    /// The text of the last reply, for a line about it.
    pub fn last_reply(&self) -> Option<(String, i64)> {
        self.replies().into_iter().rev().find(|r| !r.1.trim().is_empty()).map(|r| (r.1, r.3))
    }

    /// The reply the thread shows last, for a line about it: the messages after the turn's last
    /// tool run read as one answer, and its first message with text begins it.
    pub fn last_answer(&self) -> Option<(String, i64)> {
        let mut replies = self.replies().into_iter().peekable();
        let mut answer = Vec::new();
        for piece in &self.pieces {
            match piece {
                Piece::Tools { .. } => answer.clear(),
                Piece::Message(m) => answer.extend(replies.next_if(|r| r.0 == m.id)),
            }
        }
        // What only Stop said comes after every piece, as the thread draws it.
        answer.extend(replies);
        answer.into_iter().find(|r| !r.1.trim().is_empty()).map(|r| (r.1, r.3))
    }

    /// The background task's summary, from a `<task-notification>` prompt.
    pub fn summary(&self) -> Option<String> {
        tag(&self.prompt, "summary")
    }

    /// Whose update it is: the quoted name in its summary (`Background command "Nudge reviews"
    /// completed`), else the summary.
    pub fn update_name(&self) -> Option<String> {
        let summary = self.summary()?;
        let quoted = summary.split('"').nth(1).filter(|q| !q.trim().is_empty() && summary.matches('"').count() >= 2);
        Some(quoted.unwrap_or(&summary).trim().to_owned())
    }

    fn find_piece_call(&mut self, id: &str) -> Option<&mut Call> {
        self.pieces.iter_mut().rev().find_map(|p| match p {
            Piece::Tools { calls, .. } => calls.iter_mut().find(|c| c.id == id),
            Piece::Message(_) => None,
        })
    }
}

/// The text between `<name>` and `</name>`.
fn tag(text: &str, name: &str) -> Option<String> {
    let open = format!("<{name}>");
    let start = text.find(&open)? + open.len();
    let end = text[start..].find(&format!("</{name}>"))? + start;
    Some(text[start..end].trim().to_owned())
}

fn text(payload: &Value, field: &str) -> Option<String> {
    payload.get(field).and_then(Value::as_str).map(str::to_owned)
}

/// A number the harness may write as one or as text.
fn number(payload: &Value, field: &str) -> u64 {
    match payload.get(field) {
        Some(Value::Number(n)) => n.as_u64().unwrap_or(0),
        Some(Value::String(s)) => s.parse().unwrap_or(0),
        _ => 0,
    }
}

fn flag(payload: &Value, field: &str) -> bool {
    match payload.get(field) {
        Some(Value::Bool(b)) => *b,
        Some(Value::String(s)) => s.eq_ignore_ascii_case("true"),
        _ => false,
    }
}

/// At most `CALL_CHARS` characters, with an ellipsis when cut.
pub fn cut(text: &str, chars: usize) -> String {
    match text.char_indices().nth(chars) {
        Some((at, _)) => format!("{}…", &text[..at]),
        None => text.to_owned(),
    }
}

/// A call's input: a shell command as it was typed, anything else as JSON.
fn call_input(payload: &Value) -> String {
    let input = payload.get("tool_input").cloned().unwrap_or(Value::Null);
    let text = match &input {
        Value::String(s) => s.clone(),
        Value::Object(o) => match o.get("command").and_then(Value::as_str) {
            Some(command) => command.to_owned(),
            None => serde_json::to_string_pretty(&input).unwrap_or_default(),
        },
        Value::Null => String::new(),
        other => other.to_string(),
    };
    cut(&text, CALL_CHARS)
}

/// A call's output: Codex sends text; Claude Code an object with `stdout` and `stderr`.
fn call_output(payload: &Value) -> String {
    let response = payload.get("tool_response").cloned().unwrap_or(Value::Null);
    let text = match &response {
        Value::String(s) => s.clone(),
        Value::Object(o) if o.contains_key("stdout") || o.contains_key("stderr") => {
            let part = |k: &str| o.get(k).and_then(Value::as_str).unwrap_or_default().trim_end().to_owned();
            [part("stdout"), part("stderr")].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("\n")
        }
        Value::Null => String::new(),
        other => serde_json::to_string_pretty(other).unwrap_or_default(),
    };
    cut(&text, CALL_CHARS)
}

/// Codex's memory agent, or another harness-internal session.
fn internal(payload: &Value) -> bool {
    let cwd = text(payload, "cwd").unwrap_or_default();
    let prompt = text(payload, "prompt").unwrap_or_default();
    cwd.contains("/.codex/memories") || prompt.trim_start().starts_with("## Memory Writing Agent")
}

/// The turn ids a record names.
fn ids(payload: &Value) -> Vec<String> {
    ["turn_id", "prompt_id"].iter().filter_map(|f| text(payload, f)).filter(|s| !s.is_empty()).collect()
}

/// The conversation's turns, from records in order. Records before the first prompt (a session
/// starting) make none.
pub fn turns(recs: &[Rec]) -> Vec<Turn> {
    let mut turns: Vec<Turn> = Vec::new();
    let mut internal_ids: Vec<String> = Vec::new();
    for rec in recs {
        let p = &rec.payload;
        let named = ids(p);
        if named.iter().any(|id| internal_ids.contains(id)) {
            continue;
        }
        if rec.event == "UserPromptSubmit" {
            if internal(p) {
                internal_ids.extend(named);
                continue;
            }
            // The turn before it, if still open, was interrupted (its Stop never came). A prompt
            // sent while a turn works shares its prompt_id (Claude Code) or turn (Codex steers):
            // that one carries on.
            let prompt = text(p, "prompt").unwrap_or_default();
            if let Some(last) = turns.last_mut()
                && last.end == End::Open
            {
                let continued = named.iter().any(|id| last.ids.contains(id));
                last.end = if continued { End::Done } else { End::Stopped };
                last.end_second = Some(rec.second);
            }
            let kind =
                if prompt.trim_start().starts_with("<task-notification>") { Kind::Background } else { Kind::Mine };
            turns.push(Turn {
                key: rec.id.clone(),
                kind,
                prompt,
                second: rec.second,
                ids: named,
                pieces: Vec::new(),
                stop: None,
                end: End::Open,
                end_second: None,
            });
            continue;
        }
        if rec.event == "SessionStart" && internal(p) {
            continue;
        }
        // A call's end goes with its start, even when a prompt came between (sent while it ran).
        if rec.event == "PostToolUse"
            && let Some(id) = text(p, "tool_use_id")
            && let Some(call) = turns.iter_mut().rev().find_map(|t| t.find_piece_call(&id))
        {
            call.output = Some(call_output(p));
            continue;
        }
        let index = turns.iter().rposition(|t| named.iter().any(|id| t.ids.contains(id)));
        let Some(index) = index.or_else(|| turns.len().checked_sub(1)) else { continue };
        let turn = &mut turns[index];
        // A turn's own ids grow as its records name them (Claude's MessageDisplay adds a turn_id).
        for id in named {
            if !turn.ids.contains(&id) {
                turn.ids.push(id);
            }
        }
        match rec.event.as_str() {
            "PreToolUse" => {
                let call = Call {
                    id: text(p, "tool_use_id").unwrap_or_else(|| rec.id.clone()),
                    tool: text(p, "tool_name").unwrap_or_default(),
                    input: call_input(p),
                    output: None,
                };
                match turn.pieces.last_mut() {
                    Some(Piece::Tools { calls, .. }) => calls.push(call),
                    _ => turn.pieces.push(Piece::Tools { key: rec.id.clone(), second: rec.second, calls: vec![call] }),
                }
            }
            // Its PreToolUse is on an older page: the call still shows.
            "PostToolUse" => {
                let call = Call {
                    id: text(p, "tool_use_id").unwrap_or_else(|| rec.id.clone()),
                    tool: text(p, "tool_name").unwrap_or_default(),
                    input: call_input(p),
                    output: Some(call_output(p)),
                };
                match turn.pieces.last_mut() {
                    Some(Piece::Tools { calls, .. }) => calls.push(call),
                    _ => turn.pieces.push(Piece::Tools { key: rec.id.clone(), second: rec.second, calls: vec![call] }),
                }
            }
            "MessageDisplay" => {
                let id = text(p, "message_id").unwrap_or_else(|| rec.id.clone());
                let piece = (number(p, "index"), text(p, "delta").unwrap_or_default());
                let last = flag(p, "final");
                let found = turn.pieces.iter_mut().find_map(|piece| match piece {
                    Piece::Message(m) if m.id == id => Some(m),
                    _ => None,
                });
                match found {
                    Some(message) => {
                        if !message.parts.iter().any(|(i, _)| *i == piece.0) {
                            let at = message.parts.partition_point(|(i, _)| *i < piece.0);
                            message.parts.insert(at, piece);
                        }
                        message.last |= last;
                    }
                    None => {
                        turn.pieces.push(Piece::Message(Message { id, parts: vec![piece], last, second: rec.second }))
                    }
                }
            }
            "Stop" => {
                turn.stop = text(p, "last_assistant_message");
                turn.end = End::Done;
                turn.end_second = Some(rec.second);
            }
            IDLE if turn.end == End::Open => {
                turn.end = End::Stopped;
                turn.end_second = Some(rec.second);
            }
            _ => {}
        }
    }
    turns
}

/// What a run of calls did, in words: *Ran 2 commands and read a file*.
pub fn tools_summary(calls: &[Call]) -> String {
    // (one, many, the tool's own name when the words name it, how many)
    let mut counts: Vec<(&'static str, &'static str, String, usize)> = Vec::new();
    for call in calls {
        let (one, many) = match call.tool.as_str() {
            "Bash" | "shell" | "exec_command" | "local_shell" | "BashOutput" => ("ran a command", "ran {} commands"),
            "Read" | "NotebookRead" => ("read a file", "read {} files"),
            "Edit" | "MultiEdit" | "Write" | "NotebookEdit" | "apply_patch" => ("edited a file", "edited {} files"),
            "Grep" | "Glob" | "LS" => ("searched the files", "searched the files {} times"),
            "WebFetch" => ("read a web page", "read {} web pages"),
            "WebSearch" => ("searched the web", "searched the web {} times"),
            "Task" | "Agent" => ("asked a helper", "asked {} helpers"),
            _ => ("used {tool}", "used {tool} {} times"),
        };
        let name = if one.contains("{tool}") { call.tool.clone() } else { String::new() };
        match counts.iter_mut().find(|c| c.0 == one && c.2 == name) {
            Some(c) => c.3 += 1,
            None => counts.push((one, many, name, 1)),
        }
    }
    let phrases: Vec<String> = counts
        .iter()
        .map(|(one, many, name, n)| {
            let words = if *n == 1 { one.to_string() } else { many.replace("{}", &n.to_string()) };
            words.replace("{tool}", if name.is_empty() { "a tool" } else { name })
        })
        .collect();
    let joined = match phrases.as_slice() {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    };
    let mut chars = joined.chars();
    chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

#[cfg(test)]
#[path = "thread_tests.rs"]
mod tests;

#[cfg(test)]
pub mod tests_support {
    use super::{End, Kind, Turn};

    /// One of your turns, with nothing in it yet.
    pub fn mine_turn(key: &str, prompt: &str, second: i64) -> Turn {
        Turn {
            key: key.to_owned(),
            kind: Kind::Mine,
            prompt: prompt.to_owned(),
            second,
            ids: Vec::new(),
            pieces: Vec::new(),
            stop: None,
            end: End::Open,
            end_second: None,
        }
    }
}
