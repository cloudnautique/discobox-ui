//! The recordings in `tests/fixtures/act6/chat/`, replayed: as `harness-hooks` pages, as `/wait`
//! answers in their true order, as `/input` answers, as a `watch` stream through the real client
//! on loopback, and through the typed API and the demo.

use super::*;
use crate::api::Api;
use crate::api::conversation::{HookQuery, Input};
use crate::client::loopback::{serve, serve_stream};
use crate::client::watch::{Frame, frames};
use crate::client::{ApiClient, DemoClient};
use std::sync::Arc;

const AGENTS: [&str; 2] = ["claude", "codex"];
const SCENARIOS: [&str; 6] = ["reading", "watch", "sending", "unsent", "stop", "question"];

fn recording(agent: &str, scenario: &str) -> Recording {
    let path = format!("{}/tests/fixtures/act6/chat/{agent}/{scenario}.json", env!("CARGO_MANIFEST_DIR"));
    Recording::parse(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn ids(hooks: &[Value]) -> Vec<&str> {
    hooks.iter().map(|h| h["id"].as_str().unwrap()).collect()
}

/// The widest `until` the recording sent: every hook event the harness knows.
fn every_event(r: &Recording) -> Value {
    let widest = r.wait_requests().iter().map(|w| &w["until"]["hookEvents"]).max_by_key(|e| e.as_array().map(Vec::len));
    widest.cloned().expect("a recorded /wait")
}

/// Walking `/wait` with the recording's own `hookEvents` from before the box existed gives back
/// every record, in the server's order, as the recording was made; sorting by (`createdAt`, `id`)
/// would not. (When the files also stored a `harness-hooks`-shaped copy of the records, this walk
/// returned it exactly, record for record, so the copy was dropped and the records are derived.)
#[test]
fn waits_replay_every_record_in_true_order() {
    let mut reordered = 0;
    for agent in AGENTS {
        for scenario in SCENARIOS {
            let r = recording(agent, scenario);
            assert!(!r.hooks().is_empty(), "{agent}/{scenario}");
            let mut after = json!("1999-12-31T00:00:00Z");
            let mut walked = Vec::new();
            loop {
                let answer = r.wait(&json!({"after": after, "hookEvents": every_event(&r)}));
                if answer["reason"] == "timeout" {
                    assert_eq!(answer["resumeAfter"], after, "a time-out resumes where it was asked");
                    break;
                }
                assert_eq!(answer["reason"], "hook");
                walked.push(answer["hook"].clone());
                after = answer["resumeAfter"].clone();
            }
            assert_eq!(ids(&walked), ids(r.hooks()), "{agent}/{scenario}");
            let mut sorted = r.hooks().to_vec();
            sorted.sort_by(|a, b| {
                (a["createdAt"].as_str(), a["id"].as_str()).cmp(&(b["createdAt"].as_str(), b["id"].as_str()))
            });
            reordered += usize::from(ids(&sorted) != ids(r.hooks()));
        }
    }
    assert!(reordered > 0, "the recordings hold same-second records that (createdAt, id) reorders");
}

/// A send's confirmation, as recorded: a wait for `UserPromptSubmit` after the `/input`'s
/// `resumeAfter` returns that send's prompt; a program state is answered when asked for.
#[test]
fn a_wait_after_a_send_returns_its_prompt() {
    let r = recording("claude", "sending");
    let client = ReplayClient::new(r.clone());
    let mut input = Request::new(Operation::ExecInput).project("default").sandbox("box-1").exec("primary");
    input.payload = Some(json!({"input": [{"text": "x"}, {"key": "Enter"}]}));
    let typed: Value = serde_json::from_slice(&client.perform(&input).unwrap()).unwrap();
    let answer = r.wait(&json!({"after": typed["resumeAfter"], "hookEvents": ["UserPromptSubmit"]}));
    assert_eq!(answer["hook"]["event"], "UserPromptSubmit");
    assert!(answer["hook"]["payload"]["prompt"].as_str().unwrap().starts_with("Reply with exactly: pong."));
    let stop = recording("claude", "stop");
    let idle = stop.wait(&json!({"after": "1999-12-31T00:00:00Z", "hookEvents": [], "programStates": ["idle"]}));
    assert_eq!((idle["reason"].as_str(), idle["programStatus"]["state"].as_str()), (Some("program"), Some("idle")));
}

/// `/input` answers come back in the order they were made, a 409 as the closed terminal it is.
#[test]
fn inputs_replay_in_order_and_a_closed_terminal_is_a_409() {
    let r = recording("claude", "sending");
    let statuses: Vec<u16> = r.inputs().iter().map(|(s, _)| *s).collect();
    assert!(statuses.contains(&409), "{statuses:?}");
    let api = Api::new(Arc::new(ReplayClient::new(r)), "default");
    let typed: Vec<_> = statuses
        .iter()
        .map(|_| api.input("box-1", "primary", &[Input::Text("x".into()), Input::Key("Enter".into())]))
        .collect();
    for (status, answer) in statuses.iter().zip(&typed) {
        match answer {
            Ok(t) => assert!(*status == 200 && t.resume_after.starts_with("2000-01-01T")),
            Err(e) => assert_eq!((*status, e.status(), e.message()), (409, Some(409), "The terminal is closed.")),
        }
    }
    assert!(api.input("box-1", "primary", &[Input::Key("Enter".into())]).is_err(), "nothing more recorded");
}

/// A `harness-hooks` page: newest first by default, oldest first after `since` (inclusive, whole
/// seconds), at most `limit`, one terminal's when asked; through the typed API.
#[test]
fn pages_come_from_the_recording() {
    let r = recording("codex", "reading");
    let api = Api::new(Arc::new(ReplayClient::new(r.clone())), "default");
    let all = api.hooks("box-2", &HookQuery::default()).unwrap().hooks;
    let mut newest_first: Vec<&str> = ids(r.hooks());
    newest_first.reverse();
    assert_eq!(all.iter().map(|h| h.id.as_str()).collect::<Vec<_>>(), newest_first);
    let since = r.hooks()[3]["createdAt"].as_str().unwrap().to_owned();
    let query = HookQuery { since: Some(since.clone()), limit: Some(4), ..HookQuery::default() };
    let page = api.hooks("box-2", &query).unwrap().hooks;
    assert_eq!(page.len(), 4);
    assert!(page.iter().all(|h| h.created_at >= since), "since is inclusive");
    assert_eq!(page[0].id, r.hooks().iter().find(|h| h["createdAt"] == since.as_str()).unwrap()["id"]);
    let other = HookQuery { terminal: Some("exec-99".into()), ..HookQuery::default() };
    assert!(api.hooks("box-2", &other).unwrap().hooks.is_empty());
}

/// What the real client puts on the wire for each operation (loopback).
#[test]
fn the_real_client_routes_each_operation() {
    let (endpoint, seen) = serve(json!({"hooks": []}));
    let api = Api::new(Arc::new(ApiClient::new(endpoint, Default::default())), "p");
    let query = HookQuery { terminal: Some("exec-1".into()), limit: Some(500), ..HookQuery::default() };
    api.hooks("b", &query).unwrap();
    let (endpoint, waits) = serve(json!({"reason": "timeout", "resumeAfter": "t"}));
    let api_wait = Api::new(Arc::new(ApiClient::new(endpoint, Default::default())), "p");
    // Loopback answers a POST with `{}`: only the route is checked here.
    let _ = api_wait.wait("b", "exec-1", Some("t"), &["UserPromptSubmit"], &[], 15);
    let (endpoint, typed) = serve(json!({"resumeAfter": "t"}));
    let api_input = Api::new(Arc::new(ApiClient::new(endpoint, Default::default())), "p");
    let _ = api_input.input("b", "exec-1", &[Input::Text("hi".into()), Input::Key("Enter".into())]);
    assert_eq!(
        seen.lock().unwrap().as_slice(),
        ["GET /projects/p/sandboxes/b/agent/harness-hooks?limit=200&order=desc&terminalId=exec-1"],
        "a page asks for at most 200"
    );
    assert_eq!(waits.lock().unwrap().as_slice(), ["POST /projects/p/sandboxes/b/agent/execs/exec-1/wait"]);
    assert_eq!(typed.lock().unwrap().as_slice(), ["POST /projects/p/sandboxes/b/agent/execs/exec-1/input"]);
}

/// The `watch` stream through the real client against a loopback fake that plays the recording's
/// frames and drops the connection; a stopped box's 409.
#[test]
fn a_watch_stream_plays_on_loopback() {
    let r = recording("claude", "reading");
    let (endpoint, seen) = serve_stream(200, r.watch_frames());
    let client = ApiClient::new(endpoint, Default::default());
    let watch = Request::new(Operation::Watch).project("p").sandbox("b");
    let body = client.perform(&watch).unwrap();
    let played = frames(std::str::from_utf8(&body).unwrap());
    assert!(matches!(played.first(), Some(Frame::Execs(_))), "execs first");
    assert_eq!(played.last(), Some(&Frame::Ping));
    let hooks: Vec<Value> =
        played.iter().filter_map(|f| if let Frame::Hook(h) = f { Some(h.clone()) } else { None }).collect();
    assert_eq!(hooks, r.hooks());
    assert_eq!(seen.lock().unwrap().as_slice(), ["GET /projects/p/sandboxes/b/agent/watch"]);

    let (endpoint, _) = serve_stream(409, r#"{"error":"the box is not running"}"#.into());
    let error = ApiClient::new(endpoint, Default::default()).perform(&watch).unwrap_err();
    assert_eq!(error.http_status, Some(409));
}

/// A frame cut off mid-way is not a frame yet; data that isn't JSON is left out.
#[test]
fn only_whole_frames_are_read() {
    let text =
        "event: hook\ndata: {\"id\":\"a\"}\n\n: ping\n\nevent: hook\ndata: nope\n\nevent: hook\ndata: {\"id\":\"b\"}";
    assert_eq!(frames(text), [Frame::Hook(json!({"id":"a"})), Frame::Ping]);
}

/// The demo serves the same recording, through the same operations.
#[test]
fn the_demo_plays_the_same_recording() {
    let api = Api::new(Arc::new(DemoClient::new(false)), "demo");
    let demo = api.hooks("demo-manager", &HookQuery { order: Some("asc"), ..HookQuery::default() }).unwrap();
    let recorded = Recording::parse(DEMO_CHAT).unwrap();
    assert_eq!(demo.hooks.iter().map(|h| h.id.as_str()).collect::<Vec<_>>(), ids(recorded.hooks()));
    let waited = api.wait("demo-manager", "primary", None, &["SessionStart"], &[], 1).unwrap();
    assert_eq!(waited.hook.unwrap().event, "SessionStart");
}

/// Every recording parses, and only the conversation is served.
#[test]
fn every_recording_parses_and_nothing_else_is_served() {
    for agent in AGENTS {
        for scenario in SCENARIOS {
            let client = ReplayClient::new(recording(agent, scenario));
            assert!(client.perform(&Request::new(Operation::Sandboxes).project("p")).is_err());
        }
    }
}
