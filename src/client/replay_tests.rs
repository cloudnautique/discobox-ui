//! The recordings in `tests/fixtures/act6/chat/`, replayed: as `harness-hooks` pages, as `/wait`
//! answers in their true order, as `/input` answers, as a `watch` stream through the real client
//! on loopback, and through the typed API and the demo.

use super::*;
use crate::api::Api;
use crate::api::conversation::{HookQuery, Input};
use crate::client::loopback::{serve, serve_stream, serve_with_bodies};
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
                let answer = r.wait(&json!({"after": after, "hookEvents": every_event(&r)})).unwrap();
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
    let answer = r.wait(&json!({"after": typed["resumeAfter"], "hookEvents": ["UserPromptSubmit"]})).unwrap();
    assert_eq!(answer["hook"]["event"], "UserPromptSubmit");
    assert!(answer["hook"]["payload"]["prompt"].as_str().unwrap().starts_with("Reply with exactly: pong."));
    let stop = recording("claude", "stop");
    let idle = stop
        .wait(&json!({"after": "1999-12-31T00:00:00Z", "hookEvents": [], "programStates": [{"state": "idle"}]}))
        .unwrap();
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
    let (endpoint, waits, bodies) = serve_with_bodies(json!({}));
    let api_wait = Api::new(Arc::new(ApiClient::new(endpoint, Default::default())), "p");
    // Loopback answers a POST with `{}`, which isn't a wait's answer: the request is what's checked.
    let _ = api_wait.wait("b", "exec-1", Some("t"), &["UserPromptSubmit"], &["idle"], 15);
    let body: Value = serde_json::from_slice(&bodies.lock().unwrap()[0]).unwrap();
    let until = json!({"after": "t", "hookEvents": ["UserPromptSubmit"], "programStates": [{"state": "idle"}]});
    assert_eq!(body, json!({"until": until, "timeoutSeconds": 15}));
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

/// A `/wait` of each shape the recordings sent is what [`Api::wait`] puts on the wire for the same
/// arguments, byte for byte once parsed: `until.after` only when given, `programStates` as
/// `{state}` objects only when asked for, whole `timeoutSeconds`.
#[test]
fn the_wait_body_is_the_one_the_recordings_sent() {
    let (endpoint, _, bodies) = serve_with_bodies(json!({}));
    let api = Api::new(Arc::new(ApiClient::new(endpoint, Default::default())), "p");
    let (mut recorded, mut shapes) = (Vec::new(), Vec::new());
    for agent in AGENTS {
        for scenario in SCENARIOS {
            for request in recording(agent, scenario).wait_requests() {
                let mut shape = request.clone();
                shape["until"]["after"] = json!(request["until"]["after"].is_string());
                if shapes.contains(&shape) {
                    continue;
                }
                shapes.push(shape);
                let until = &request["until"];
                let names = |list: &str| -> Vec<String> {
                    let items = until[list].as_array().into_iter().flatten();
                    items.map(|n| n.as_str().or(n["state"].as_str()).unwrap().to_owned()).collect()
                };
                let (hooks, states) = (names("hookEvents"), names("programStates"));
                let hooks: Vec<&str> = hooks.iter().map(String::as_str).collect();
                let states: Vec<&str> = states.iter().map(String::as_str).collect();
                let seconds = request["timeoutSeconds"].as_u64().unwrap();
                let _ = api.wait("b", "primary", until["after"].as_str(), &hooks, &states, seconds);
                recorded.push(request.clone());
            }
        }
    }
    let sent: Vec<Value> = bodies.lock().unwrap().iter().map(|b| serde_json::from_slice(b).unwrap()).collect();
    assert!(recorded.len() >= 4, "a wait of each shape: {}", recorded.len());
    assert_eq!(sent.len(), recorded.len());
    for (sent, recorded) in sent.iter().zip(&recorded) {
        assert_eq!(sent, recorded);
    }
}

/// A wait's `timeoutSeconds`: a fraction rounds up, at most 60, 15 when not given.
#[test]
fn a_wait_asks_for_whole_seconds() {
    use crate::client::api::conversation::wait_seconds;
    for (asked, sent) in [(json!(2.5), 3), (json!(0), 0), (json!(0.1), 1), (json!(20), 20), (json!(500), 60)] {
        assert_eq!(wait_seconds(&json!({ "timeoutSeconds": asked })), sent, "{asked}");
    }
    assert_eq!(wait_seconds(&json!({})), 15);
    let (endpoint, _, bodies) = serve_with_bodies(json!({}));
    let client = ApiClient::new(endpoint, Default::default());
    let mut wait = Request::new(Operation::HookWait).project("p").sandbox("b").exec("primary");
    wait.payload = Some(json!({"until": {"hookEvents": ["Stop"]}, "timeoutSeconds": 2.5}));
    let _ = client.perform(&wait);
    let body: Value = serde_json::from_slice(&bodies.lock().unwrap()[0]).unwrap();
    assert_eq!(body["timeoutSeconds"], 3);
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

/// A first wait from "now" that times out still answers with a cursor: the recording's end, as a
/// real server would answer with its own now. Through the demo, as the chat will call it.
#[test]
fn a_timed_out_wait_with_no_after_resumes_at_the_recordings_end() {
    let api = Api::new(Arc::new(DemoClient::new(false)), "demo");
    let waited = api.wait("demo-manager", "primary", None, &["NoSuchEvent"], &[], 1).unwrap();
    assert_eq!(waited.reason, "timeout");
    let r = Recording::parse(DEMO_CHAT).unwrap();
    let last = r.wait_requests().iter().filter_map(|w| Instant::parse(w["until"]["after"].as_str()?)).max();
    let end = Instant::parse(&waited.resume_after).expect("a time");
    assert!(last.is_some_and(|last| end >= last), "{} is the latest time the server gave", waited.resume_after);
}

/// The replay reads a page's payload as the route does, and refuses an `after` that isn't a time.
#[test]
fn the_replay_is_no_more_forgiving_than_the_route() {
    let r = recording("codex", "reading");
    let client = ReplayClient::new(r.clone());
    let page = |payload: Value| {
        let mut request = Request::new(Operation::HarnessHooks).project("p").sandbox("box-2");
        request.payload = Some(payload);
        let body: Value = serde_json::from_slice(&client.perform(&request).unwrap()).unwrap();
        body["hooks"].as_array().unwrap().iter().map(|h| h["id"].as_str().unwrap().to_owned()).collect::<Vec<_>>()
    };
    assert_eq!(page(json!({"limit": 0})).len(), 1, "a limit of 0 is sent as 1");
    let since = r.hooks()[0]["createdAt"].clone();
    assert_eq!(page(json!({"order": "sideways", "since": since}))[0], ids(r.hooks())[0], "oldest first after since");
    assert_eq!(page(json!({"order": "sideways"}))[0], *ids(r.hooks()).last().unwrap(), "else newest first");
    let error = r.wait(&json!({"after": "not a time", "hookEvents": every_event(&r)})).unwrap_err();
    assert_eq!(error.http_status, Some(400));
    let mut wait = Request::new(Operation::HookWait).project("p").sandbox("box-2").exec("primary");
    wait.payload = Some(json!({"until": {"after": 7, "hookEvents": every_event(&r)}}));
    assert!(client.perform(&wait).is_err(), "an after that isn't text is refused too");
}

/// A stopped box's `/wait` is refused as it was recorded (409), and waits keep being refused
/// until an `/input` starts the box; the `/input` answers play in their own order.
#[test]
fn a_stopped_box_refuses_waits_as_recorded() {
    let r = recording("codex", "sending");
    assert_eq!(r.refused_waits().iter().map(|(s, _)| *s).collect::<Vec<_>>(), [409, 409]);
    let replay = ReplayClient::new(r);
    replay.stop();
    let api = Api::new(Arc::new(replay), "default");
    for _ in 0..2 {
        let error = api.wait("box-3", "primary", None, &["UserPromptSubmit"], &[], 15).unwrap_err();
        assert_eq!(error.status(), Some(409));
        assert!(error.message().contains("is stopped"), "{}", error.message());
    }
    assert!(api.wait("box-3", "primary", None, &["UserPromptSubmit"], &[], 15).is_err(), "nothing more recorded");
    let _ = api.input("box-3", "primary", &[Input::Key("Enter".into())]);
    assert!(api.wait("box-3", "primary", None, &["UserPromptSubmit"], &[], 15).is_ok(), "the input started it");
}

/// A page's `limit` is clamped as a number, not wrapped through `u32`.
#[test]
fn a_huge_limit_is_the_most_a_page_asks_for() {
    use crate::client::api::conversation::hooks_query;
    for (limit, sent) in [(0u64, 1), (1, 1), (201, 200), (500, 200), (4_294_967_296, 200), (4_294_967_446, 200)] {
        assert_eq!(hooks_query(&json!({ "limit": limit })).limit, sent, "{limit}");
    }
    assert_eq!(hooks_query(&json!({})).limit, 200);
}
