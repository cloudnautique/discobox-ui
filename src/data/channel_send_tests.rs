//! Sending and stopping (SPEC §3 "Sending", §8 Chat), on the spike's recordings only: nothing
//! here reaches a box.

use super::*;
use crate::client::flaky::{Fail, Flaky};
use crate::client::replay::{Recording, ReplayClient};
use std::sync::Arc;

fn file(name: &str) -> String {
    let path = format!("{}/tests/fixtures/act6/chat/{name}.json", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(path).unwrap()
}

/// The `n`th `/input` call of a recording: its text and the `resumeAfter` it was answered with.
fn input(name: &str, n: usize) -> (String, String) {
    let file: Value = serde_json::from_str(&file(name)).unwrap();
    let step = file["segments"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|s| s["steps"].as_array().unwrap())
        .filter(|s| s["path"].as_str().is_some_and(|p| p.ends_with("/input")))
        .nth(n)
        .unwrap()
        .clone();
    let text = step["request"]["input"].as_array().unwrap().iter().filter_map(|i| i["text"].as_str()).collect();
    (text, step["response"]["resumeAfter"].as_str().unwrap_or_default().to_owned())
}

fn channel(recording: Recording, fail: Option<Fail>) -> (ManagerChannel, Arc<ReplayClient>) {
    let replay = Arc::new(ReplayClient::new(recording));
    let client = Flaky::new(replay.clone(), fail);
    (ManagerChannel::new(Api::new(Arc::new(client), "default"), "box-1"), replay)
}

fn whole(name: &str) -> Recording {
    Recording::parse(&file(name)).unwrap()
}

#[test]
fn a_message_goes_as_one_paste_and_enter_and_is_confirmed_by_its_prompt() {
    for agent in ["claude", "codex"] {
        let name = format!("{agent}/sending");
        let (text, _) = input(&name, 0);
        assert!(text.contains('\n'), "the recording's first message has two lines");
        let (chat, replay) = channel(Recording::segments(&file(&name), &["idle"]).unwrap(), None);
        let delivery = chat.send(&text);
        assert!(
            matches!(&delivery, Delivery::Confirmed { prompt, merged: false, .. } if *prompt == text),
            "{agent}: {delivery:?}"
        );
        assert_eq!(
            replay.typed(),
            vec![serde_json::json!([{ "text": text }, { "key": "Enter" }])],
            "{agent}: one call"
        );
    }
}

#[test]
fn a_message_sent_while_it_works_is_confirmed_too() {
    for agent in ["claude", "codex"] {
        let name = format!("{agent}/sending");
        let (chat, replay) = channel(Recording::segments(&file(&name), &["working"]).unwrap(), None);
        let (first, _) = input(&name, 1);
        let (second, _) = input(&name, 2);
        assert!(matches!(chat.send(&first), Delivery::Confirmed { .. }), "{agent}");
        assert!(matches!(chat.send(&second), Delivery::Confirmed { merged: false, .. }), "{agent}: mid-turn");
        assert_eq!(replay.typed().len(), 2);
    }
}

#[test]
fn unsent_text_at_the_prompt_stops_the_send_before_anything_is_typed() {
    for agent in ["claude", "codex"] {
        let name = format!("{agent}/unsent");
        let recording = whole(&name);
        // The recording typed the draft itself first; this transport starts after it.
        let (chat, replay) = channel(recording, None);
        let (draft, _) = input(&name, 0);
        assert_eq!(draft, "draft typed by someone else");
        assert_eq!(chat.send("Reply with exactly: chat message."), Delivery::Unsent, "{agent}");
        assert!(replay.typed().is_empty(), "{agent}: nothing is sent");
    }
}

/// Text typed over a draft goes in after it (the spike): still sent, and said so.
#[test]
fn a_prompt_that_ends_with_the_message_was_sent_with_the_draft_in_front() {
    for agent in ["claude", "codex"] {
        let name = format!("{agent}/unsent");
        let (chat, _) = channel(whole(&name), None);
        let (text, after) = input(&name, 1);
        let delivery = chat.confirm(&after, &text, 1);
        assert!(
            matches!(&delivery, Delivery::Confirmed { prompt, merged: true, .. } if prompt.starts_with("draft typed by someone else")),
            "{agent}: {delivery:?}"
        );
    }
}

/// SPEC §8: a dropped connection while sending says *Not confirmed*, and one message was sent.
#[test]
fn a_dropped_connection_is_not_confirmed_and_nothing_is_sent_twice() {
    let name = "claude/sending";
    let (text, _) = input(name, 0);
    for (fail, after) in [(Fail::DropWait, true), (Fail::DropInput, false)] {
        let (chat, replay) = channel(Recording::segments(&file(name), &["idle"]).unwrap(), Some(fail));
        let delivery = chat.send(&text);
        assert!(
            matches!(&delivery, Delivery::Unconfirmed { after: a } if a.is_some() == after),
            "{fail:?}: {delivery:?}"
        );
        assert_eq!(replay.typed().len(), 1, "{fail:?}: sent once");
    }
}

#[test]
fn a_closed_terminal_or_a_refusal_is_said_and_never_retried() {
    let name = "claude/sending";
    // The box stopped after the first message: typing answers 409 (and starts the box).
    let segments = ["idle", "stopped box: /input 409 starts it"];
    let (chat, replay) = channel(Recording::segments(&file(name), &segments).unwrap(), None);
    let (first, _) = input(name, 0);
    assert!(matches!(chat.send(&first), Delivery::Confirmed { .. }));
    assert_eq!(chat.send("hello after stop"), Delivery::Closed);
    assert_eq!(replay.typed().len(), 2, "one call each");

    let (chat, _) = channel(Recording::segments(&file(name), &["idle"]).unwrap(), Some(Fail::RefuseInput));
    assert_eq!(chat.send(&first), Delivery::Refused);
    let (chat, replay) = channel(Recording::segments(&file(name), &["idle"]).unwrap(), Some(Fail::Screen));
    assert!(matches!(chat.send(&first), Delivery::Unchecked(_)));
    assert!(replay.typed().is_empty(), "a terminal that can't be checked isn't typed to");
}

#[test]
fn another_prompt_first_is_not_a_confirmation() {
    let name = "claude/sending";
    let (chat, _) = channel(Recording::segments(&file(name), &["idle"]).unwrap(), None);
    let (_, after) = input(name, 0);
    assert!(matches!(chat.confirm(&after, "something else entirely", 1), Delivery::Unconfirmed { after: Some(_) }));
}

#[test]
fn stop_is_escape_once() {
    for agent in ["claude", "codex"] {
        let (chat, replay) = channel(whole(&format!("{agent}/stop")), None);
        chat.stop().unwrap();
        assert_eq!(replay.typed(), vec![serde_json::json!([{ "key": "Escape" }])], "{agent}");
    }
}

fn screen(lines: &[&str], row: usize, col: usize) -> Screen {
    Screen {
        lines: lines.iter().map(|l| (*l).to_owned()).collect(),
        cursor_row: row,
        cursor_col: col,
        ..Screen::default()
    }
}

#[test]
fn unsent_text_is_read_from_the_cursor_not_the_row() {
    let rule = "\u{2500}".repeat(20);
    let rule = rule.as_str();
    // Claude Code: an empty prompt, a draft, and a draft of two lines.
    assert!(!unsent(&screen(&[rule, "\u{276f}\u{a0}", rule], 1, 2)));
    assert!(unsent(&screen(&[rule, "\u{276f}\u{a0}draft", rule], 1, 7)));
    assert!(unsent(&screen(&[rule, "\u{276f}\u{a0}first line", "  second", rule], 2, 8)));
    // Codex: its placeholder reads like text, but the cursor is at the start.
    assert!(!unsent(&screen(&["\u{203a} Ask Codex to do anything", "", "  gpt-5"], 0, 2)));
    assert!(unsent(&screen(&["\u{203a} hello", "", "  gpt-5"], 0, 7)));
    // The cursor somewhere else: nothing to say.
    assert!(!unsent(&screen(&["output", "more output"], 1, 9)));
    assert!(!unsent(&screen(&[], 3, 9)));
}

#[test]
fn a_paste_keeps_newlines_and_tabs_and_nothing_else_it_cant_carry() {
    assert_eq!(clean("a\r\nb\rc\td"), "a\nb\nc\td");
    assert_eq!(clean("\u{1b}[200~x\u{1b}[201~"), "x");
    assert_eq!(clean("bell\u{7}\u{1b}[31mred"), "bell[31mred");
}

/// Over the real client, a message was never sent: the send read the screen of the virtual
/// `primary`, which the client refuses before asking (`route.rs`), and every message ended *Not
/// sent · Couldn't check its terminal*. It reads the agent terminal's own screen.
#[test]
fn over_the_real_client_a_message_reads_the_agent_terminals_own_screen_and_is_sent() {
    use std::io::{BufRead, BufReader, Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let base = "/projects/default/sandboxes/box-1/agent/execs";
    let server = std::thread::spawn(move || {
        let mut paths = Vec::new();
        for _ in 0..4 {
            let (stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream);
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            let path = line.split(' ').nth(1).unwrap().to_owned();
            let mut length = 0;
            loop {
                line.clear();
                reader.read_line(&mut line).unwrap();
                if let Some(v) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    length = v.trim().parse().unwrap();
                }
                if line == "\r\n" {
                    break;
                }
            }
            let mut body = vec![0; length];
            reader.read_exact(&mut body).unwrap();
            let answer = if path == base {
                r#"{"execs":[{"id":"shell-1","status":"running","tty":true},{"id":"ex_agent","status":"running","tty":true,"primary":true}]}"#.to_owned()
            } else if path.starts_with(&format!("{base}/ex_agent/screen")) {
                r#"{"rows":3,"cols":40,"cursorRow":1,"cursorCol":2,"lines":["","❯ ",""]}"#.to_owned()
            } else if path.ends_with("/input") {
                r#"{"resumeAfter":"2000-01-01T00:00:00.1Z"}"#.to_owned()
            } else {
                r#"{"reason":"hook","resumeAfter":"2000-01-01T00:00:00.2Z","hook":{"id":"evt-1","event":"UserPromptSubmit","canonicalEvent":"UserPromptSubmit","createdAt":"2000-01-01T00:00:00Z","payload":{"prompt":"hello"}}}"#.to_owned()
            };
            let reply = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}",
                answer.len()
            );
            reader.get_mut().write_all(reply.as_bytes()).unwrap();
            paths.push(path);
        }
        paths
    });
    crate::net::transport::runtime();
    let client = crate::client::ApiClient::new(
        crate::net::endpoint::Endpoint::Http(format!("http://{address}")),
        crate::net::iroh::IrohOptions::default(),
    );
    let chat = ManagerChannel::new(Api::new(Arc::new(client), "default"), "box-1");
    let delivery = chat.send("hello");
    assert!(matches!(&delivery, Delivery::Confirmed { prompt, .. } if prompt == "hello"), "{delivery:?}");
    let paths = server.join().unwrap();
    assert_eq!(paths[0], base, "it finds the agent terminal");
    assert!(paths[1].starts_with(&format!("{base}/ex_agent/screen")), "{paths:?}");
    assert!(paths[2].ends_with("/input"), "{paths:?}");
}
