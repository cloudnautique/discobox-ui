//! The frames of a box's live stream (`GET …/agent/watch`, text/event-stream): an `execs` event
//! first and on every change, a `hook` event for each hook recorded after the stream opened, and a
//! comment every 15 s while quiet. A 409 means the box isn't running (the stream never starts it);
//! a 404, that its agent predates the stream. Defined for the chat; nothing reads it yet.

use serde_json::Value;

#[derive(Clone, Debug, PartialEq)]
pub enum Frame {
    /// Every exec with its title, `programStatus` and `screenChangedAt`.
    Execs(Value),
    /// One `HarnessHookLog`.
    Hook(Value),
    /// The keep-alive comment.
    Ping,
}

/// The whole frames in `text`, in order. A frame cut off at the end (no blank line yet), an event
/// of another name, and data that isn't JSON are left out.
pub fn frames(text: &str) -> Vec<Frame> {
    let mut out = Vec::new();
    let mut blocks: Vec<&str> = text.split("\n\n").collect();
    // What follows the last blank line hasn't ended yet.
    blocks.pop();
    for block in blocks {
        let (mut event, mut data, mut comment) = ("message", String::new(), false);
        for line in block.lines() {
            if let Some(name) = line.strip_prefix("event:") {
                event = name.trim();
            } else if let Some(more) = line.strip_prefix("data:") {
                if !data.is_empty() {
                    data.push('\n');
                }
                data.push_str(more.strip_prefix(' ').unwrap_or(more));
            } else if line.starts_with(':') {
                comment = true;
            }
        }
        let value = || serde_json::from_str::<Value>(&data).ok();
        match event {
            "execs" => out.extend(value().map(Frame::Execs)),
            "hook" => out.extend(value().map(Frame::Hook)),
            _ if comment && data.is_empty() => out.push(Frame::Ping),
            _ => {}
        }
    }
    out
}
