//! The project's server-sent event log. Keep the accepted cursor separate from
//! an incomplete replay so that a broken initial snapshot can be read again.

use super::{ClientError, Result};
use crate::model::{Program, Sandbox};
use crate::net::transport::{EventBody, Transport};
use rand::Rng;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::time::Duration;

const MAX_BLOCK: usize = 128 << 10;
const MAX_REPLAY: usize = 16 << 20;
const IDLE: Duration = Duration::from_secs(50);

pub type Publish = Box<dyn Fn(Update) + Send + Sync>;

pub enum Update {
    Offline,
    Current,
    Replace(BTreeMap<String, BoxEvent>),
    Upsert(Box<BoxEvent>),
    Delete(String),
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BoxEvent {
    project_id: String,
    pub sandbox_id: String,
    name: String,
    state: String,
    display_state: String,
    runtime_state: Option<String>,
    error_message: Option<String>,
    parent_sandbox_id: Option<String>,
    tags: Option<BTreeMap<String, String>>,
    program: Option<Program>,
}

impl BoxEvent {
    pub fn applying(&self, metadata: Option<&Sandbox>) -> Sandbox {
        let mut row = metadata.cloned().unwrap_or_else(|| Sandbox {
            id: self.sandbox_id.clone(),
            display_name: self.name.clone(),
            ..Default::default()
        });
        row.project_id.clone_from(&self.project_id);
        row.parent_sandbox_id.clone_from(&self.parent_sandbox_id);
        row.config.name = Some(self.name.clone());
        row.runtime.state.clone_from(&self.state);
        row.runtime.display_state = Some(self.display_state.clone());
        row.runtime.runtime_state.clone_from(&self.runtime_state);
        row.runtime.error_message.clone_from(&self.error_message);
        if self.error_message.is_none() {
            row.runtime.error_reason = None;
        }
        row.meta.get_or_insert_with(Default::default).tags.clone_from(&self.tags);
        row.project_program = Some(self.program.clone().unwrap_or_default());
        row
    }
}

// Blocks can straddle HTTP chunks, including a UTF-8 sequence or the CR of CRLF.
#[derive(Default)]
struct Parser {
    pending: Vec<u8>,
    line_start: usize,
}

impl Parser {
    fn feed(&mut self, chunk: &[u8], mut accept: impl FnMut(&[u8]) -> Result<()>) -> Result<()> {
        for line in chunk.split_inclusive(|&byte| byte == b'\n') {
            if self.pending.len() + line.len() > MAX_BLOCK {
                return Err(ClientError::new("Project event block too large"));
            }
            self.pending.extend_from_slice(line);
            if line.ends_with(b"\n") {
                if matches!(&self.pending[self.line_start..], b"\n" | b"\r\n") {
                    accept(&self.pending[..self.line_start])?;
                    self.pending.clear();
                }
                self.line_start = self.pending.len();
            }
        }
        Ok(())
    }
}

#[derive(Default)]
struct Replay {
    cursor: Option<i64>,
    staged: BTreeMap<String, BoxEvent>,
    last_staged: Option<i64>,
    staged_bytes: usize,
}

impl Replay {
    /// An initial replay was accepted (a checkpoint came), so a new connection can continue from it.
    fn can_resume(&self) -> bool {
        self.cursor.is_some()
    }

    fn interrupted(&mut self) {
        if self.cursor.is_none() {
            *self = Self::default();
        }
    }

    fn accept(&mut self, frame: Frame<'_>, project: &str) -> Result<Option<Update>> {
        if frame.event == "reset" {
            *self = Self::default();
            return Ok(Some(Update::Offline));
        }
        if matches!(frame.event, "sandbox.created" | "sandbox.updated" | "sandbox.deleted") {
            let id = frame.cursor()?;
            if self.cursor.or(self.last_staged).is_some_and(|previous| id <= previous) {
                return Ok(None);
            }
            let event: BoxEvent = serde_json::from_str(&frame.data)
                .map_err(|e| ClientError::new(format!("Invalid project event: {e}")))?;
            // "default" is also a valid alias for a client without access to the project record.
            if (project != "default" && event.project_id != project)
                || event.project_id.is_empty()
                || event.sandbox_id.is_empty()
            {
                return Err(ClientError::new("Project event has an invalid project or task identifier"));
            }
            let deleted = frame.event == "sandbox.deleted" || event.state == "deleted";
            if self.cursor.is_some() {
                self.cursor = Some(id);
                return Ok(Some(if deleted {
                    Update::Delete(event.sandbox_id)
                } else {
                    Update::Upsert(Box::new(event))
                }));
            }
            self.staged_bytes += frame.wire_bytes;
            if self.staged_bytes > MAX_REPLAY {
                return Err(ClientError::new("Project event replay too large"));
            }
            self.last_staged = Some(id);
            if deleted {
                self.staged.remove(&event.sandbox_id);
            } else {
                self.staged.insert(event.sandbox_id.clone(), event);
            }
        } else if frame.is_checkpoint() {
            let id = frame.cursor()?;
            if let Some(cursor) = self.cursor {
                self.cursor = Some(cursor.max(id));
            } else {
                if self.last_staged.is_some_and(|last| last > id) {
                    return Err(ClientError::new("Incomplete project event replay"));
                }
                self.cursor = Some(id);
                return Ok(Some(Update::Replace(std::mem::take(&mut self.staged))));
            }
        }
        Ok(None)
    }
}

#[derive(Default)]
struct Frame<'a> {
    id: Option<&'a str>,
    event: &'a str,
    data: String,
    retry: Option<u64>,
    heartbeat: bool,
    wire_bytes: usize,
}

impl<'a> Frame<'a> {
    fn parse(block: &'a [u8]) -> Result<Self> {
        let text = std::str::from_utf8(block).map_err(|e| ClientError::new(e.to_string()))?;
        let mut frame = Self { wire_bytes: block.len(), ..Self::default() };
        for line in text.lines() {
            let (field, value) = line.split_once(':').unwrap_or((line, ""));
            let value = value.strip_prefix(' ').unwrap_or(value);
            match field {
                "" => frame.heartbeat = true,
                "id" => frame.id = Some(value),
                "event" => frame.event = value,
                "data" => {
                    frame.data.push_str(value);
                    frame.data.push('\n');
                }
                "retry" => frame.retry = value.parse().ok(),
                _ => {}
            }
        }
        Ok(frame)
    }

    fn is_checkpoint(&self) -> bool {
        self.id.is_some() && self.event.is_empty() && self.data.is_empty()
    }

    fn cursor(&self) -> Result<i64> {
        self.id
            .and_then(|id| id.parse::<i64>().ok())
            .filter(|&id| id >= 0)
            .ok_or_else(|| ClientError::new("Invalid project event cursor"))
    }
}

pub(super) async fn subscribe(transport: &Transport, path: &str, project: &str, publish: Publish) {
    let mut subscription = Subscription { project, publish, replay: Replay::default(), hint: 2.0, failures: 0 };
    loop {
        match transport.open_events(path, subscription.replay.cursor).await {
            Ok(Some(body)) => {
                let _ = subscription.read(body).await;
            }
            Ok(None) => {
                (subscription.publish)(Update::Offline);
                return;
            }
            Err(_) => {}
        }
        (subscription.publish)(Update::Offline);
        subscription.replay.interrupted();
        let delay = (subscription.hint * 2f64.powi(subscription.failures)).min(60.0);
        subscription.failures = (subscription.failures + 1).min(6);
        let jitter = rand::thread_rng().gen_range(0.0..=delay / 5.0);
        tokio::time::sleep(Duration::from_secs_f64((delay + jitter).min(60.0))).await;
    }
}

struct Subscription<'a> {
    project: &'a str,
    publish: Publish,
    replay: Replay,
    hint: f64,
    failures: i32,
}

impl Subscription<'_> {
    async fn read(&mut self, mut body: EventBody) -> Result<()> {
        let mut parser = Parser::default();
        let mut current = false;
        // A stream picked up again from an accepted cursor is current at once: the server sends only
        // what came after it, and no checkpoint until something happens. Waiting for one left the app
        // polling the whole inventory every few seconds for as long as the boxes were quiet.
        if self.replay.can_resume() {
            current = true;
            (self.publish)(Update::Current);
        }
        while let Some(chunk) = tokio::time::timeout(IDLE, body.chunk())
            .await
            .map_err(|_| ClientError::new("Project event stream went idle"))??
        {
            parser.feed(&chunk, |block| {
                let frame = Frame::parse(block)?;
                if let Some(ms) = frame.retry {
                    self.hint = (ms as f64 / 1000.0).clamp(1.0, 60.0);
                }
                if frame.heartbeat {
                    self.failures = 0;
                }
                let checkpoint = frame.is_checkpoint();
                if let Some(update) = self.replay.accept(frame, self.project)? {
                    if matches!(update, Update::Offline) {
                        current = false;
                    }
                    (self.publish)(update);
                }
                if checkpoint && !current {
                    current = true;
                    (self.publish)(Update::Current);
                }
                Ok(())
            })?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn accept(replay: &mut Replay, block: &str) -> Result<Option<Update>> {
        replay.accept(Frame::parse(block.as_bytes())?, "project")
    }

    fn event(id: i64, kind: &str, state: &str) -> String {
        format!(
            "id: {id}\nevent: sandbox.{kind}\ndata: {}\n",
            serde_json::json!({
                "projectId": "project", "sandboxId": "box", "name": "box",
                "state": state, "displayState": "running", "program": { "state": "working" }
            })
        )
    }

    #[test]
    fn parses_split_frames_and_enforces_the_block_limit() {
        let mut parser = Parser::default();
        let mut blocks = Vec::new();
        for chunk in [&b"retry: 2000\r\n\r"[..], b"\nid: 8\n", b"\n: ping\n\n"] {
            parser
                .feed(chunk, |block| {
                    let frame = Frame::parse(block)?;
                    blocks.push((frame.retry, frame.id.map(str::to_owned), frame.heartbeat));
                    Ok(())
                })
                .unwrap();
        }
        assert_eq!(blocks, vec![(Some(2000), None, false), (None, Some("8".into()), false), (None, None, true)]);
        assert!(parser.feed(&vec![b'a'; MAX_BLOCK + 1], |_| Ok(())).is_err());
    }

    #[test]
    fn a_stream_is_current_on_reconnect_only_once_a_replay_was_accepted() {
        let mut replay = Replay::default();
        assert!(!replay.can_resume(), "nothing accepted yet: wait for the first checkpoint");
        accept(&mut replay, "id: 15\n").unwrap();
        replay.interrupted();
        assert!(replay.can_resume(), "a checkpoint was accepted: the next connection continues from it");
        assert!(matches!(accept(&mut replay, "event: reset\ndata: {}\n").unwrap(), Some(Update::Offline)));
        assert!(!replay.can_resume(), "a reset throws the cursor away");
    }

    #[test]
    fn initial_replay_commits_at_checkpoint_and_resumes_after_accepted_events() {
        let mut replay = Replay::default();
        let update = event(10, "updated", "ready");
        assert!(accept(&mut replay, &update).unwrap().is_none());
        assert!(replay.cursor.is_none());
        replay.interrupted();
        assert!(replay.staged.is_empty());
        assert!(accept(&mut replay, &update).unwrap().is_none());
        assert!(accept(&mut replay, "id: 9\n").is_err());
        let Some(Update::Replace(rows)) = accept(&mut replay, "id: 15\n").unwrap() else {
            panic!("expected the checkpoint to replace the inventory");
        };
        assert_eq!(rows.len(), 1);
        assert!(accept(&mut replay, &event(15, "deleted", "deleted")).unwrap().is_none());
        assert!(
            matches!(accept(&mut replay, &event(16, "deleted", "deleted")).unwrap(), Some(Update::Delete(id)) if id == "box")
        );
        replay.interrupted();
        assert_eq!(replay.cursor, Some(16));
        assert!(matches!(accept(&mut replay, "event: reset\ndata: {}\n").unwrap(), Some(Update::Offline)));
        assert!(replay.cursor.is_none());
        assert!(matches!(accept(&mut replay, "id: 3\n").unwrap(), Some(Update::Replace(rows)) if rows.is_empty()));
    }

    #[test]
    fn http_subscription_sends_sse_headers_and_falls_back_on_unavailable_route() {
        use std::io::{BufRead, BufReader, Write};
        use std::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint = crate::net::endpoint::Endpoint::Http(format!("http://{}", listener.local_addr().unwrap()));
        let server = std::thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            let lines: Vec<_> =
                BufReader::new(&socket).lines().map(|line| line.unwrap()).take_while(|line| !line.is_empty()).collect();
            assert_eq!(lines[0], "GET /projects/project/events HTTP/1.1");
            assert!(lines.iter().any(|line| line.eq_ignore_ascii_case("Accept: text/event-stream")));
            assert!(lines.iter().any(|line| line.eq_ignore_ascii_case("Last-Event-ID: 16")));
            socket.write_all(b"HTTP/1.1 405 Method Not Allowed\r\nContent-Length: 0\r\n\r\n").unwrap();
        });
        let transport = Transport::new(endpoint, Default::default());
        assert!(
            crate::net::transport::runtime()
                .block_on(transport.open_events("/projects/project/events", Some(16)))
                .unwrap()
                .is_none()
        );
        server.join().unwrap();
    }
}
