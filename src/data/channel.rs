//! A manager's conversation as the chat reads it (Act 6): pages of its hook records, and the
//! records after a point in the server's true order. Reading only, from hooks, never the screen.
//! Sending and stopping (slice 8) go through it too: [`ManagerChannel::send`] and
//! [`ManagerChannel::stop`].
//!
//! One channel serves every transport: the HTTP API, the replay of a recording
//! (`client::replay`) and the demo (which plays a recording too), because each is a
//! [`crate::client::Client`] under the same [`Api`].
//!
//! **Order.** A page's `createdAt` has whole seconds and its ids are random, so a page from a real
//! server may put a second's records in any order. Only `/wait` gives the true order: each answer's
//! `resumeAfter` has nanoseconds. [`ManagerChannel::follow`] walks `/wait` from a point and says
//! where each record came, so the reader can put a second's records in the order they happened.

use crate::api::conversation::{HookQuery, HookRecord, Input};
use crate::api::{Api, ApiError};
use crate::model::Screen;
use serde_json::Value;

/// The most records one page holds (the route's limit).
pub const PAGE: u32 = 200;

/// The terminal the chat reads: the box's agent (`primary`, which the server resolves).
const PRIMARY: &str = "primary";

/// The hook events the chat shows something for, by their canonical names. A `/wait` names them
/// all (`"*"` is not a wildcard).
pub const EVENTS: [&str; 8] = [
    "SessionStart",
    "UserPromptSubmit",
    "PreToolUse",
    "PostToolUse",
    "PermissionRequest",
    "Notification",
    "MessageDisplay",
    "Stop",
];

/// The program states a walk stops on: an open turn closes on `idle` (an interrupt makes no hook).
pub const STATES: [&str; 4] = ["idle", "working", "done", "blocked"];

/// How long the last call of a walk waits for something new, in seconds. Short: a walk runs on a
/// schedule, and the next one picks up where this one stopped.
const WAIT_SECONDS: u64 = 1;

/// The most `/wait` calls in one walk; a busy agent's walk carries on at the next tick.
const STEPS: usize = 60;

/// How long a send waits for its prompt to arrive, in seconds (SPEC §3: *Not confirmed in 15 s*).
pub const CONFIRM_SECONDS: u64 = 15;

/// What became of a message (SPEC §3 "Sending", and the slice 1 spike). Every outcome but
/// `Unconfirmed` is certain; none of them is ever retried by the app.
#[derive(Clone, Debug, PartialEq)]
pub enum Delivery {
    /// Its prompt arrived: the record that says so. `merged` when text already at the terminal's
    /// prompt went in front of it (the prompt ends with what was sent).
    Confirmed { id: String, prompt: String, merged: bool },
    /// Typed, or perhaps typed, but its prompt didn't arrive in time, or the connection dropped.
    /// `after` is where it went in, when the server said: a matching prompt after it still counts.
    Unconfirmed { after: Option<String> },
    /// Text someone else left at the terminal's prompt: nothing was sent.
    Unsent,
    /// The terminal had ended (409). The server starts a stopped box when typed to, so the box is
    /// probably starting; the text was not delivered.
    Closed,
    /// This sign-in may read the manager but not type to it (403).
    Refused,
    /// Its terminal couldn't be read to check for unsent text: nothing was sent.
    Unchecked(String),
}

/// Strips what a paste can't carry: bracketed-paste markers, and control characters other than
/// newline and tab (SPEC §3 "Sending" 2). Line endings become `\n`.
pub fn clean(text: &str) -> String {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let text = text.replace("\u{1b}[200~", "").replace("\u{1b}[201~", "");
    text.chars().filter(|c| matches!(c, '\n' | '\t') || !c.is_control()).collect()
}

/// The prompt glyphs of the agents the chat sends to: Claude Code's `❯`, Codex's `›`.
const PROMPTS: [char; 2] = ['\u{276f}', '\u{203a}'];

/// Whether the screen shows text at the agent's prompt that wasn't sent (the spike's rule). The
/// cursor sits in the prompt: on its first row past the glyph and a space, or on a later row of
/// the same prompt (a draft of several lines). The row's text alone can't tell: Codex shows a
/// placeholder there. A screen with the cursor elsewhere says nothing is there.
pub fn unsent(screen: &Screen) -> bool {
    let Some(row) = screen.lines.get(screen.cursor_row) else { return false };
    let first = |line: &str| line.trim_start().starts_with(PROMPTS);
    if first(row) {
        return screen.cursor_col > 2;
    }
    // A later row of a prompt with several lines: walk up through the prompt to its first row.
    for line in screen.lines[..screen.cursor_row].iter().rev() {
        if first(line) {
            return true;
        }
        let rule = line.trim_start().starts_with('\u{2500}');
        if rule || line.trim().is_empty() || !line.starts_with(' ') {
            return false;
        }
    }
    false
}

/// What a walk found.
#[derive(Clone, Debug, Default)]
pub struct Followed {
    /// Each record with where it came in the true order (its `resumeAfter`).
    pub records: Vec<(HookRecord, String)>,
    /// The program states reported, in order, with where each came.
    pub states: Vec<(String, String)>,
    /// Where the next walk starts.
    pub cursor: String,
    /// The walk stopped at its step limit with more to read.
    pub more: bool,
}

/// One manager's conversation on one computer.
#[derive(Clone)]
pub struct ManagerChannel {
    api: Api,
    box_id: String,
}

impl ManagerChannel {
    pub fn new(api: Api, box_id: impl Into<String>) -> ManagerChannel {
        ManagerChannel { api, box_id: box_id.into() }
    }

    /// The newest `limit` records, oldest first, as the page gave them (see the module's note on
    /// order).
    pub fn newest(&self, limit: u32) -> Result<Vec<HookRecord>, ApiError> {
        let query = HookQuery { order: Some("desc"), limit: Some(limit.min(PAGE)), ..HookQuery::default() };
        let mut page = self.api.hooks(&self.box_id, &query)?.hooks;
        page.reverse();
        Ok(page)
    }

    /// Up to `limit` records at or before `until` (whole seconds, inclusive: the caller drops
    /// repeats by id), oldest first.
    pub fn older(&self, until: &str, limit: u32) -> Result<Vec<HookRecord>, ApiError> {
        let query = HookQuery {
            until: Some(until.to_owned()),
            order: Some("desc"),
            limit: Some(limit.min(PAGE)),
            ..HookQuery::default()
        };
        let mut page = self.api.hooks(&self.box_id, &query)?.hooks;
        page.reverse();
        Ok(page)
    }

    /// Up to a page of records at or after `since` (whole seconds, inclusive), oldest first.
    pub fn since(&self, since: &str) -> Result<Vec<HookRecord>, ApiError> {
        let query =
            HookQuery { since: Some(since.to_owned()), order: Some("asc"), limit: Some(PAGE), ..HookQuery::default() };
        Ok(self.api.hooks(&self.box_id, &query)?.hooks)
    }

    /// Sends `text` to the agent's terminal and says what became of it. It reads the screen first
    /// and sends nothing over text left at the prompt; then types the text and Enter in one
    /// call, once, and waits up to 15 s for its prompt from where it went in. Never retried: a
    /// failed call is an outcome, and sending again is the person's choice. Send only to a
    /// running box: a stopped one is started by typing to it (409).
    pub fn send(&self, text: &str) -> Delivery {
        // The screen is read from the agent's terminal by its own id: the client never reads a
        // virtual `primary` (`client/api/route.rs`), so asking for one failed before any request
        // and every message ended *Couldn't check its terminal*.
        let screen = self
            .agent_terminal()
            .and_then(|exec| self.api.screen(&self.box_id, &exec).map_err(|e| e.message().to_owned()));
        match screen {
            Ok(screen) if unsent(&screen) => return Delivery::Unsent,
            Ok(_) => {}
            Err(message) => return Delivery::Unchecked(message),
        }
        let text = clean(text);
        let typed =
            match self.api.input(&self.box_id, PRIMARY, &[Input::Text(text.clone()), Input::Key("Enter".into())]) {
                Ok(typed) => typed,
                Err(e) if e.status() == Some(409) => return Delivery::Closed,
                Err(e) if e.status() == Some(403) => return Delivery::Refused,
                // The connection dropped, or the server failed: it may have arrived.
                Err(_) => return Delivery::Unconfirmed { after: None },
            };
        self.confirm(&typed.resume_after, &text, CONFIRM_SECONDS)
    }

    /// The id of the box's agent terminal, the one `primary` names, while it runs.
    fn agent_terminal(&self) -> Result<String, String> {
        let execs = self.api.execs(&self.box_id).map_err(|e| e.message().to_owned())?;
        execs
            .execs
            .into_iter()
            .find(|e| e.primary && e.is_running())
            .map(|e| e.id)
            .ok_or_else(|| "Its agent terminal isn’t running.".to_owned())
    }

    /// Waits up to `seconds` for the prompt `text` made, after `after`. A different prompt there
    /// first (someone else's), a time-out or a dropped connection: not confirmed.
    pub fn confirm(&self, after: &str, text: &str, seconds: u64) -> Delivery {
        let unconfirmed = Delivery::Unconfirmed { after: Some(after.to_owned()) };
        let Ok(waited) = self.api.wait(&self.box_id, PRIMARY, Some(after), &["UserPromptSubmit"], &[], seconds) else {
            return unconfirmed;
        };
        let Some(hook) = waited.hook.filter(|_| waited.reason == "hook") else { return unconfirmed };
        let prompt = hook.payload.get("prompt").and_then(Value::as_str).unwrap_or_default().to_owned();
        let sent = text.trim_end();
        if prompt.trim_end() == sent {
            Delivery::Confirmed { id: hook.id, prompt, merged: false }
        } else if !sent.is_empty() && prompt.trim_end().ends_with(sent) {
            Delivery::Confirmed { id: hook.id, prompt, merged: true }
        } else {
            unconfirmed
        }
    }

    /// *Stop*: Escape, once. No hook comes of it; the turn closes when the program goes idle.
    pub fn stop(&self) -> Result<(), ApiError> {
        self.api.input(&self.box_id, PRIMARY, &[Input::Key("Escape".into())]).map(|_| ())
    }

    /// Walks `/wait` on the agent's terminal from `after`, one record or state at a time, until
    /// nothing new comes within a second or the step limit. A stopped box answers 409 and is not
    /// started by it.
    pub fn follow(&self, after: &str) -> Result<Followed, ApiError> {
        let mut found = Followed { cursor: after.to_owned(), ..Followed::default() };
        for _ in 0..STEPS {
            let waited = self.api.wait(&self.box_id, PRIMARY, Some(&found.cursor), &EVENTS, &STATES, WAIT_SECONDS)?;
            let at = waited.resume_after.clone();
            match (waited.reason.as_str(), waited.hook) {
                ("hook", Some(hook)) => found.records.push((hook, at.clone())),
                ("program", _) => {
                    let state = waited.program_status.as_ref().and_then(|s| s.get("state")).and_then(Value::as_str);
                    if let Some(state) = state {
                        found.states.push((state.to_owned(), at.clone()));
                    }
                }
                _ => return Ok(found),
            }
            if at.is_empty() || at == found.cursor {
                return Ok(found);
            }
            found.cursor = at;
        }
        found.more = true;
        Ok(found)
    }
}

/// A point just before the second `created_at` began, so a walk from it gives that whole second
/// again in its true order. `None` when `created_at` isn't a time.
pub fn before_second(created_at: &str) -> Option<String> {
    let at = chrono::DateTime::parse_from_rfc3339(created_at).ok()?.with_timezone(&chrono::Utc);
    let start = at.timestamp();
    let before = chrono::DateTime::<chrono::Utc>::from_timestamp(start - 1, 999_999_999)?;
    Some(before.to_rfc3339_opts(chrono::SecondsFormat::Nanos, true))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::replay::{Recording, ReplayClient};
    use std::sync::Arc;

    fn channel(file: &str) -> ManagerChannel {
        let path = format!("{}/tests/fixtures/act6/chat/{file}.json", env!("CARGO_MANIFEST_DIR"));
        let recording = Recording::parse(&std::fs::read_to_string(path).unwrap()).unwrap();
        ManagerChannel::new(Api::new(Arc::new(ReplayClient::new(recording)), "default"), "box-1")
    }

    #[test]
    fn a_point_before_a_second_takes_the_whole_second_again() {
        assert_eq!(before_second("2000-01-01T00:12:18Z").as_deref(), Some("2000-01-01T00:12:17.999999999Z"));
        assert_eq!(before_second("not a time"), None);
    }

    #[test]
    fn the_newest_page_comes_oldest_first_and_older_pages_reach_back() {
        let chat = channel("claude/reading");
        let newest = chat.newest(3).unwrap();
        assert_eq!(newest.len(), 3);
        assert!(newest[0].created_at <= newest[2].created_at);
        let all = chat.newest(PAGE).unwrap();
        let until = &all[2].created_at;
        let older = chat.older(until, PAGE).unwrap();
        assert!(older.len() < all.len() && older.iter().all(|r| r.created_at <= *until));
        let since = chat.since(&newest[0].created_at).unwrap();
        assert!(since.iter().any(|r| r.id == newest[2].id));
    }

    #[test]
    fn a_walk_gives_records_in_their_true_order_and_the_states_between() {
        let chat = channel("claude/reading");
        let all = chat.newest(PAGE).unwrap();
        let start = before_second(&all[0].created_at).unwrap();
        let walked = chat.follow(&start).unwrap();
        let ids: Vec<&str> = walked.records.iter().map(|(r, _)| r.id.as_str()).collect();
        let page: Vec<&str> = all.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(ids, page, "the replay's page keeps true order too");
        assert!(walked.states.iter().any(|(s, _)| s == "working"));
        assert!(!walked.more);
        // Where it stopped is where the next walk starts: nothing new.
        let again = chat.follow(&walked.cursor).unwrap();
        assert!(again.records.is_empty() && again.states.is_empty());
    }
}

#[cfg(test)]
#[path = "channel_send_tests.rs"]
mod send_tests;
