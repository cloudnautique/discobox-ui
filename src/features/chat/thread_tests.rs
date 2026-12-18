//! The parser against the spike's real recordings (tests/fixtures/act6/chat/).

use super::*;
use crate::client::replay::Recording;
use crate::features::chat::fold::{self, Item, ReportMark, TaskMark};

fn recording(file: &str) -> Recording {
    let path = format!("{}/tests/fixtures/act6/chat/{file}.json", env!("CARGO_MANIFEST_DIR"));
    Recording::parse(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// The recording's records in their true order, as a walk would give them.
fn recs(file: &str) -> Vec<Rec> {
    recording(file)
        .hooks()
        .iter()
        .enumerate()
        .map(|(i, h)| {
            let at = chrono::DateTime::parse_from_rfc3339(h["createdAt"].as_str().unwrap()).unwrap();
            Rec {
                id: h["id"].as_str().unwrap().to_owned(),
                event: h["canonicalEvent"].as_str().or(h["event"].as_str()).unwrap().to_owned(),
                second: at.timestamp(),
                nanos: None,
                seq: i as u64,
                payload: h["payload"].clone(),
            }
        })
        .collect()
}

/// The same records as a server that sorts a second's records by random id would page them: each
/// second's records in an order that isn't the true one.
fn pessimistic(file: &str) -> Vec<Rec> {
    let mut all = recs(file);
    let mut out: Vec<Rec> = Vec::new();
    while !all.is_empty() {
        let second = all[0].second;
        let n = all.iter().take_while(|r| r.second == second).count();
        let mut group: Vec<Rec> = all.drain(..n).collect();
        group.reverse();
        out.extend(group);
    }
    for (i, r) in out.iter_mut().enumerate() {
        r.seq = i as u64;
    }
    order(&mut out);
    out
}

/// Each Claude message as its pieces say, joined by index: what the replies must be exactly.
fn messages(file: &str) -> Vec<String> {
    let mut by_id: Vec<(String, Vec<(u64, String)>)> = Vec::new();
    for h in recording(file).hooks().iter().filter(|h| h["event"] == "MessageDisplay") {
        let p = &h["payload"];
        let id = p["message_id"].as_str().unwrap().to_owned();
        let piece = (p["index"].as_u64().unwrap(), p["delta"].as_str().unwrap().to_owned());
        match by_id.iter_mut().find(|(i, _)| *i == id) {
            Some((_, pieces)) => pieces.push(piece),
            None => by_id.push((id, vec![piece])),
        }
    }
    by_id
        .into_iter()
        .map(|(_, mut pieces)| {
            pieces.sort_by_key(|(i, _)| *i);
            pieces.into_iter().map(|(_, d)| d).collect()
        })
        .collect()
}

fn replies(turns: &[Turn]) -> Vec<String> {
    turns.iter().filter(|t| t.kind == Kind::Mine).flat_map(|t| t.replies().into_iter().map(|r| r.1)).collect()
}

#[test]
fn a_recorded_claude_conversation_rebuilds_its_replies_exactly() {
    for file in ["claude/reading", "claude/stop", "claude/question"] {
        let want = messages(file);
        assert!(!want.is_empty(), "{file}");
        assert_eq!(replies(&turns(&recs(file))), want, "{file}, in true order");
        assert_eq!(replies(&turns(&pessimistic(file))), want, "{file}, paged in another order within each second");
    }
    // The reply that said "Tea is…", ran a tool, then wrote two paragraphs keeps all three parts;
    // Stop alone held only the paragraphs.
    let all = turns(&recs("claude/reading"));
    let tea = all.iter().find(|t| t.prompt.contains("tea")).unwrap();
    let said = tea.replies();
    assert_eq!(said.len(), 2);
    assert!(said[0].1.starts_with("Tea is"));
    assert!(said[1].1.contains("Clouds form") && said[1].1.contains("Different clouds"), "the piece after Stop joins");
    assert!(said.iter().all(|r| !r.2), "nothing is still being written");
}

#[test]
fn a_codex_conversation_shows_its_final_replies_and_never_its_memory_agent() {
    for file in ["codex/reading", "codex/stop", "codex/sending"] {
        let records = recs(file);
        let stops: Vec<String> = records
            .iter()
            .filter(|r| {
                r.event == "Stop" && !r.payload["last_assistant_message"].as_str().unwrap().starts_with("<scrubbed")
            })
            .map(|r| r.payload["last_assistant_message"].as_str().unwrap().to_owned())
            .collect();
        for records in [records.clone(), pessimistic(file)] {
            let all = turns(&records);
            assert_eq!(replies(&all), stops, "{file}");
            assert!(all.iter().all(|t| !t.prompt.contains("Memory Writing Agent")), "{file}");
            assert!(all.iter().all(|t| t.kind == Kind::Mine), "{file}");
        }
    }
    // The memory agent's Stop came between your prompt and its reply: your turn stays yours.
    let all = turns(&recs("codex/reading"));
    assert_eq!(all[0].prompt, "Reply with exactly the word: ready");
    assert_eq!(all[0].end, End::Done);
    let tools: Vec<&Call> = all
        .iter()
        .flat_map(|t| &t.pieces)
        .filter_map(|p| match p {
            Piece::Tools { calls, .. } => Some(calls),
            Piece::Message(_) => None,
        })
        .flatten()
        .collect();
    assert_eq!(tools.len(), 1, "only your turn's call: {tools:?}");
    assert_eq!(tools[0].input, "echo one; sleep 3; echo two");
    assert_eq!(tools[0].output.as_deref(), Some("one\ntwo\n"));
}

#[test]
fn a_message_sent_while_it_works_joins_the_turn_and_a_task_notification_is_an_update() {
    let all = turns(&recs("claude/sending"));
    let prompts: Vec<(&str, Kind)> = all.iter().map(|t| (t.prompt.as_str(), t.kind)).collect();
    assert!(prompts.iter().any(|(p, k)| p.starts_with("Second message sent while you work") && *k == Kind::Mine));
    let update = all.iter().find(|t| t.kind == Kind::Background).expect("the task notification");
    assert_eq!(update.update_name().as_deref(), Some("Sleep 25 seconds then print"));
    // The call started before the second message ends where it started.
    let first = all.iter().find(|t| t.prompt.contains("sleep 25")).unwrap();
    let calls: Vec<&Call> = first
        .pieces
        .iter()
        .flat_map(|p| match p {
            Piece::Tools { calls, .. } => calls.iter().collect(),
            Piece::Message(_) => Vec::new(),
        })
        .collect();
    assert!(calls.iter().all(|c| c.output.is_some()), "{calls:?}");
    // Codex steers: both messages, then one reply.
    let codex = turns(&recs("codex/sending"));
    let second = codex.iter().position(|t| t.prompt.starts_with("Second message")).unwrap();
    assert_eq!(codex[second - 1].end, End::Done);
    assert_eq!(codex[second].replies().last().unwrap().1, "second seen.");
}

#[test]
fn an_interrupt_makes_no_hook_and_the_turn_reads_stopped() {
    for (file, agent) in [("claude/stop", "Claude"), ("codex/stop", "Codex")] {
        let mut records = recs(file);
        let all = turns(&records);
        // Without the program's state the next prompt closes it.
        assert_eq!(all[0].end, End::Stopped, "{agent}");
        // The walk saw the program go idle: that closes it as soon as it comes.
        records.truncate(1);
        assert_eq!(turns(&records)[0].end, End::Open);
        let second = records[0].second + 8;
        records.push(Rec { id: "idle".into(), event: IDLE.into(), second, nanos: None, seq: 99, payload: Value::Null });
        assert_eq!(turns(&records)[0].end, End::Stopped, "{agent}");
    }
}

#[test]
fn records_of_one_second_take_the_true_order_once_a_walk_gave_it() {
    let rec = |id: &str, event: &str, nanos: Option<u32>, seq: u64| Rec {
        id: id.into(),
        event: event.into(),
        second: 10,
        nanos,
        seq,
        payload: Value::Null,
    };
    // By meaning: the prompt, the tool, the reply, the end.
    let mut page =
        vec![rec("d", "Stop", None, 0), rec("a", "MessageDisplay", None, 1), rec("b", "UserPromptSubmit", None, 2)];
    order(&mut page);
    assert_eq!(page.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(), ["b", "a", "d"]);
    // A walk's order wins: a late piece after Stop stays after it.
    let mut walked = vec![
        rec("d", "Stop", Some(5), 0),
        rec("a", "MessageDisplay", Some(9), 1),
        rec("b", "UserPromptSubmit", Some(1), 2),
    ];
    order(&mut walked);
    assert_eq!(walked.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(), ["b", "d", "a"]);
}

#[test]
fn tool_runs_say_what_they_did() {
    let call = |tool: &str| Call { id: tool.into(), tool: tool.into(), input: String::new(), output: None };
    assert_eq!(tools_summary(&[call("Bash")]), "Ran a command");
    assert_eq!(tools_summary(&[call("Bash"), call("Bash"), call("Read")]), "Ran 2 commands and read a file");
    assert_eq!(
        tools_summary(&[call("Read"), call("Edit"), call("Grep"), call("mcp__x")]),
        "Read a file, edited a file, searched the files and used mcp__x"
    );
    let long = "x".repeat(CALL_CHARS + 10);
    assert_eq!(cut(&long, CALL_CHARS).chars().count(), CALL_CHARS + 1);
}

/// A turn, by hand: a prompt, a reply, an end.
fn said(id: u32, second: i64, prompt: &str, reply: &str) -> Vec<Rec> {
    let rec = |n: u32, event: &str, payload: Value| Rec {
        id: format!("evt-{id}-{n}"),
        event: event.into(),
        second,
        nanos: None,
        seq: u64::from(id) * 10 + u64::from(n),
        payload,
    };
    let turn = format!("turn-{id}");
    vec![
        rec(0, "UserPromptSubmit", serde_json::json!({ "prompt": prompt, "turn_id": turn })),
        rec(1, "Stop", serde_json::json!({ "last_assistant_message": reply, "turn_id": turn })),
    ]
}

fn notification(name: &str) -> String {
    format!(
        "<task-notification>\n<status>completed</status>\n<summary>Background command \"{name}\" completed</summary>\n</task-notification>"
    )
}

#[test]
fn forty_background_turns_between_two_of_your_messages_fold_into_one_line() {
    let mut records = said(0, 1_000, "Keep the review queue moving overnight", "Will do.");
    for i in 1..=40 {
        records.extend(said(
            i,
            1_000 + 60 * i64::from(i),
            &notification("Nudge reviews"),
            &format!("CI passed on #{i}\nMore."),
        ));
    }
    records.extend(said(99, 10_000, "Morning. What's ready to merge?", "Two are ready."));
    let all = turns(&records);
    let report = ReportMark { path: "/r/queue.md".into(), title: "Review queue".into(), second: 1_000 + 60 * 20 + 1 };
    let failed = TaskMark { id: "box-failed".into(), second: 1_000 + 60 * 30 + 1 };
    let items = fold::items(&all, &[failed], &[report]);
    let kinds: Vec<&str> = items
        .iter()
        .map(|i| match i {
            Item::Day { .. } => "day",
            Item::Mine { .. } => "mine",
            Item::Reply { .. } => "reply",
            Item::Tools { .. } => "tools",
            Item::Stopped { .. } => "stopped",
            Item::Updates { .. } => "updates",
            Item::Tasks { .. } => "tasks",
            Item::Report { .. } => "report",
        })
        .collect();
    assert_eq!(kinds, ["day", "mine", "reply", "updates", "report", "tasks", "day", "mine", "reply"]);
    let Some(Item::Updates { rows, .. }) = items.iter().find(|i| matches!(i, Item::Updates { .. })) else { panic!() };
    assert_eq!(rows.len(), 40);
    assert_eq!((rows[0].text.as_str(), rows[39].text.as_str()), ("CI passed on #1", "CI passed on #40"));
    // The sidebar's line is the last reply to you, never to an update.
    assert_eq!(fold::last_said(&all).map(|(t, _)| t).as_deref(), Some("Two are ready."));
    let without_last: Vec<Turn> = all[..all.len() - 1].to_vec();
    assert_eq!(fold::last_said(&without_last).map(|(t, _)| t).as_deref(), Some("Will do."));
}

#[test]
fn while_an_update_is_handled_the_chat_says_whose() {
    let mut records = said(0, 1_000, "Hello", "Hi.");
    records.push(Rec {
        id: "bg".into(),
        event: "UserPromptSubmit".into(),
        second: 1_100,
        nanos: None,
        seq: 100,
        payload: serde_json::json!({ "prompt": notification("Nudge reviews"), "turn_id": "bg" }),
    });
    let all = turns(&records);
    assert_eq!(fold::handling(&all).as_deref(), Some("Nudge reviews"));
    assert!(!fold::working(&all[..1]));
    assert_eq!(fold::handling(&all[..1]), None);
}
