//! For tests: transports that fail one of the conversation's calls the way a network, a server or
//! a terminal can. [`Flaky`] is over a [`ReplayClient`]; [`Watched`] is over the demo and logs
//! every call it is asked.

use super::replay::ReplayClient;
use super::{Client, ClientError, DemoClient, Operation, Request, Result};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};

/// Which call fails, and how.
#[derive(Clone, Copy, Debug)]
pub enum Fail {
    /// The wait for the prompt loses its connection.
    DropWait,
    /// Typing reaches the box, and the connection drops on the way back.
    DropInput,
    /// Typing is refused (403).
    RefuseInput,
    /// The screen can't be read (500).
    Screen,
}

pub struct Flaky {
    replay: Arc<ReplayClient>,
    fail: Option<Fail>,
}

impl Flaky {
    pub fn new(replay: Arc<ReplayClient>, fail: Option<Fail>) -> Flaky {
        Flaky { replay, fail }
    }
}

impl Client for Flaky {
    fn perform(&self, request: &Request) -> Result<Vec<u8>> {
        let lost = || ClientError::new("The connection was lost.");
        match (self.fail, request.operation) {
            (Some(Fail::DropWait), Operation::HookWait) => Err(lost()),
            (Some(Fail::DropInput), Operation::ExecInput) => {
                let _ = self.replay.perform(request);
                Err(lost())
            }
            (Some(Fail::RefuseInput), Operation::ExecInput) => Err(ClientError::from_status(403, "refused")),
            (Some(Fail::Screen), Operation::Screen) => Err(ClientError::from_status(500, "failed")),
            _ => self.replay.perform(request),
        }
    }
}

/// How the demo's terminal answers, past what the demo does itself.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Twist {
    #[default]
    None,
    /// Someone left text at its prompt.
    Draft,
    /// The wait for the prompt loses its connection.
    DropWait,
    /// Typing answers 409: its terminal had ended.
    Closed,
}

/// Each call asked of a [`Watched`] demo: the operation's name, its box, and what was typed.
pub type Log = Arc<Mutex<Vec<(String, String, Value)>>>;

/// The demo, recording what is asked of it.
pub struct Watched {
    inner: DemoClient,
    log: Log,
    twist: Arc<Mutex<Twist>>,
}

impl Watched {
    pub fn new(inner: DemoClient, log: Log, twist: Arc<Mutex<Twist>>) -> Watched {
        Watched { inner, log, twist }
    }
}

impl Client for Watched {
    fn perform(&self, request: &Request) -> Result<Vec<u8>> {
        let typed = request.payload.as_ref().map(|p| p["input"].clone()).unwrap_or_default();
        let sandbox = request.sandbox_id.clone().unwrap_or_default();
        self.log.lock().unwrap().push((format!("{:?}", request.operation), sandbox, typed));
        let twist = *self.twist.lock().unwrap();
        match (twist, request.operation) {
            (Twist::Draft, Operation::Screen) => Ok(serde_json::to_vec(&json!({
                "rows": 3, "cols": 40, "cursorRow": 1, "cursorCol": 9,
                "lines": ["\u{2500}\u{2500}\u{2500}", "\u{276f}\u{a0}half a", "\u{2500}\u{2500}\u{2500}"],
            }))
            .unwrap()),
            (Twist::DropWait, Operation::HookWait) => Err(ClientError::new("The connection was lost.")),
            (Twist::Closed, Operation::ExecInput) => {
                Err(ClientError::answered(409, br#"{"error":"sandbox exec has ended"}"#, || "409".into()))
            }
            _ => self.inner.perform(request),
        }
    }

    fn is_demo(&self) -> bool {
        true
    }
}
