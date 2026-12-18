//! The chat lane's demo (Act 6): a manager's conversation, served from the same recording the
//! replay tests use (`tests/fixtures/act6/chat/`), so `--demo`, the scenes and CI show what a real
//! agent sent. Any box answers with it for now; the lane picks which.
//!
//! The recording's times start at 2000-01-01, so the demo moves them to end two minutes before
//! it first reads, like the rest of the demo's times, which count back from now. It moves them by
//! whole seconds, so what shared a second still does.

//!
//! The demo's manager answers what you send it (slice 8): the prompt arrives at once, as a real
//! agent's does, and the reply a couple of seconds later, through the same hooks the chat reads.
//! *Stop* (Escape) drops a reply not yet given and says the program went idle, with no `Stop`
//! hook, as the spike recorded.

use serde_json::{Value, json};

use super::{DemoClient, Inner};
use crate::client::replay::{DEMO_CHAT, Recording, ReplayClient};
use crate::client::{Operation, Request, Result};

/// What the demo's manager says to anything you send.
pub const DEMO_REPLY: &str = "On it. I\u{2019}ll start a task for that and report back here.";

/// How long the demo's manager takes to answer, in seconds.
const ANSWERS_AFTER: f64 = 2.5;

/// The demo manager's conversation: the recording, and what it is yet to say.
pub(super) struct DemoChat {
    replay: ReplayClient,
    /// `/wait` answers that happen later, each with when it happens (Unix seconds).
    due: Vec<(f64, Value)>,
    turns: u64,
    /// The latest time it has said anything so far: what it says next comes after, as on a real
    /// box (a reply still to come doesn't count).
    last: f64,
}

impl DemoClient {
    pub(super) fn chat(inner: &mut Inner, request: &Request) -> Result<Vec<u8>> {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());
        let chat = inner.chat.get_or_insert_with(|| DemoChat {
            replay: ReplayClient::new(recent(DEMO_CHAT, now as i64)),
            due: Vec::new(),
            turns: 0,
            last: 0.0,
        });
        chat.come_due(now);
        if request.operation == Operation::ExecInput {
            let input = request.payload.as_ref().map(|p| p["input"].clone()).unwrap_or_default();
            return Ok(serde_json::to_vec(&chat.typed(&input, now)).expect("JSON"));
        }
        chat.replay.answer(request)
    }
}

impl DemoChat {
    /// What has happened by `now` joins the conversation.
    fn come_due(&mut self, now: f64) {
        let (due, later): (Vec<_>, Vec<_>) = std::mem::take(&mut self.due).into_iter().partition(|(at, _)| *at <= now);
        self.due = later;
        for (_, answer) in due {
            self.replay.push(answer);
        }
    }

    /// Something typed into its terminal: text and Enter is a message, Escape stops it.
    fn typed(&mut self, input: &Value, now: f64) -> Value {
        let items = input.as_array().cloned().unwrap_or_default();
        let text: String = items.iter().filter_map(|i| i["text"].as_str()).collect();
        let enter = items.iter().any(|i| i["key"] == "Enter");
        let now = now.max(self.last + 0.001);
        if items.iter().any(|i| i["key"] == "Escape") {
            self.due.clear();
            self.replay.push(state("idle", now + 0.01));
            self.last = now + 0.01;
        } else if enter && !text.trim().is_empty() {
            self.turns += 1;
            let n = self.turns;
            let prompt = format!("demo-prompt-{n}");
            self.replay.push(hook(
                &format!("demo-{n}-prompt"),
                "UserPromptSubmit",
                now + 0.05,
                json!({ "prompt": text, "prompt_id": prompt }),
            ));
            self.replay.push(state("working", now + 0.06));
            let then = now + ANSWERS_AFTER;
            self.last = now + 0.06;
            let message = json!({ "prompt_id": prompt, "message_id": format!("demo-msg-{n}"), "index": 0, "final": true, "delta": DEMO_REPLY });
            self.due.push((then, hook(&format!("demo-{n}-say"), "MessageDisplay", then, message)));
            let stop = json!({ "prompt_id": prompt, "last_assistant_message": DEMO_REPLY });
            self.due.push((then + 0.01, hook(&format!("demo-{n}-stop"), "Stop", then + 0.01, stop)));
            self.due.push((then + 0.02, state("idle", then + 0.02)));
        }
        json!({ "resumeAfter": at(now) })
    }
}

/// A `resumeAfter` for Unix seconds, with nanoseconds.
fn at(second: f64) -> String {
    let nanos = (second.fract() * 1e9) as u32;
    chrono::DateTime::from_timestamp(second as i64, nanos)
        .unwrap_or_default()
        .to_rfc3339_opts(chrono::SecondsFormat::Nanos, true)
}

/// A `/wait` answer carrying one hook record.
fn hook(id: &str, event: &str, second: f64, payload: Value) -> Value {
    let created = chrono::DateTime::from_timestamp(second as i64, 0)
        .unwrap_or_default()
        .to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    let record = json!({ "id": id, "event": event, "canonicalEvent": event, "createdAt": created,
        "terminalId": "exec-1", "payload": payload });
    json!({ "reason": "hook", "hook": record, "resumeAfter": at(second) })
}

/// A `/wait` answer saying the program went to `name`.
fn state(name: &str, second: f64) -> Value {
    json!({ "reason": "program", "programStatus": { "state": name }, "resumeAfter": at(second) })
}

/// How long before `now` the recording ends.
const ENDED_AGO: i64 = 120;

/// `text`'s recording with every time moved so that its last one is `ENDED_AGO` before `now`.
pub(super) fn recent(text: &str, now: i64) -> Recording {
    let mut file: Value = serde_json::from_str(text).expect("the demo's recording is JSON");
    let mut last = None;
    visit(&mut file, &mut |at| last = last.max(Some(at.timestamp())));
    let by = last.map_or(0, |last| now - ENDED_AGO - last);
    visit(&mut file, &mut |at| *at += chrono::Duration::seconds(by));
    Recording::parse(&file.to_string()).expect("the demo's recording parses")
}

/// Calls `f` on every time in `value` (a string that parses as RFC 3339), and writes back what
/// it leaves.
fn visit(value: &mut Value, f: &mut impl FnMut(&mut chrono::DateTime<chrono::Utc>)) {
    match value {
        Value::String(text) => {
            if let Ok(at) = chrono::DateTime::parse_from_rfc3339(text) {
                let mut at = at.to_utc();
                f(&mut at);
                *text = at.to_rfc3339_opts(chrono::SecondsFormat::AutoSi, true);
            }
        }
        Value::Array(items) => items.iter_mut().for_each(|v| visit(v, f)),
        Value::Object(map) => map.values_mut().for_each(|v| visit(v, f)),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn demo(now: f64) -> DemoChat {
        DemoChat { replay: ReplayClient::new(recent(DEMO_CHAT, now as i64)), due: Vec::new(), turns: 0, last: 0.0 }
    }

    /// The next record after `after`, as a walk reads it.
    fn next(chat: &DemoChat, after: &str) -> Value {
        let until = json!({ "after": after, "hookEvents": ["UserPromptSubmit", "MessageDisplay", "Stop"], "programStates": [{"state": "idle"}] });
        let mut request = crate::client::Request::new(Operation::HookWait);
        request.payload = Some(json!({ "until": until }));
        serde_json::from_slice(&chat.replay.answer(&request).unwrap()).unwrap()
    }

    #[test]
    fn the_demo_manager_answers_what_it_is_sent_and_stops_on_escape() {
        let now = 1_800_000_000.0;
        let mut chat = demo(now);
        let sent = chat.typed(&json!([{ "text": "Ship it" }, { "key": "Enter" }]), now);
        let after = sent["resumeAfter"].as_str().unwrap().to_owned();
        let prompt = next(&chat, &after);
        assert_eq!(prompt["hook"]["payload"]["prompt"], "Ship it", "its prompt at once");
        let resume = prompt["resumeAfter"].as_str().unwrap().to_owned();
        assert_eq!(next(&chat, &resume)["reason"], "timeout", "nothing more yet");
        chat.come_due(now + ANSWERS_AFTER + 1.0);
        let reply = next(&chat, &resume);
        assert_eq!(reply["hook"]["payload"]["delta"], DEMO_REPLY);
        // Escape before it answers: no reply, and the program goes idle with no Stop hook.
        let sent = chat.typed(&json!([{ "text": "Another" }, { "key": "Enter" }]), now + 10.0);
        let after = sent["resumeAfter"].as_str().unwrap().to_owned();
        chat.typed(&json!([{ "key": "Escape" }]), now + 10.5);
        chat.come_due(now + 30.0);
        let seen: Vec<String> = std::iter::successors(Some(next(&chat, &after)), |a| {
            (a["reason"] != "timeout").then(|| next(&chat, a["resumeAfter"].as_str().unwrap()))
        })
        .map(|a| a["hook"]["event"].as_str().or(a["programStatus"]["state"].as_str()).unwrap_or("timeout").to_owned())
        .collect();
        assert_eq!(seen, ["UserPromptSubmit", "idle", "timeout"]);
    }

    #[test]
    fn the_demo_conversation_ends_just_before_now_in_the_recorded_order() {
        let now = 1_800_000_000;
        let recorded = Recording::parse(DEMO_CHAT).unwrap();
        let moved = recent(DEMO_CHAT, now);
        let second =
            |h: &Value| chrono::DateTime::parse_from_rfc3339(h["createdAt"].as_str().unwrap()).unwrap().timestamp();
        let last = moved.hooks().iter().map(second).max().unwrap();
        assert!((now - ENDED_AGO - 60..=now - ENDED_AGO).contains(&last), "ends just before now: {last}");
        let ids = |r: &Recording| r.hooks().iter().map(|h| h["id"].clone()).collect::<Vec<_>>();
        assert_eq!(ids(&moved), ids(&recorded), "the same records in the same order");
        let gaps = |r: &Recording| r.hooks().iter().map(second).map(|s| s - second(&r.hooks()[0])).collect::<Vec<_>>();
        assert_eq!(gaps(&moved), gaps(&recorded), "whole seconds apart as recorded");
    }
}
