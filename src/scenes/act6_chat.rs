//! The chat lane's `--snap` scenes (Act 6, SPEC §8): each one it adds, light and dark, goes here.
//! Dark is the same scene with `DISCOBOX_SNAP_APPEARANCE=dark`.
//!
//! - `chat-manager`: the demo manager opens on its chat, which plays the real Claude Code
//!   recording the replay tests use (board 18).
//! - `chat-updates`: an overnight run of background updates folded into one line between two of
//!   your messages, opened, with a task the manager started among them (board 24).
//! - `chat-task`: one of the manager's tasks open in the pane beside the chat, on its Activity
//!   (board 21).
//! - `chat-terminal`: the manager's own terminal in the pane beside the chat (board 20).
//! - `chat-states`: a message that may not have arrived (*Not confirmed*), and text someone left
//!   at the terminal's prompt over the message box (board 23).
//! - `chat-working`: a message sent while the manager works, about the task open beside the
//!   chat, with the next one written and *Stop* (boards 20 and 23).
//! - `chat-stopped`: a stopped manager's chat: *Start*, and a box that sends nothing (board 23).

use super::*;
use crate::api::conversation::HookRecord;
use crate::features::chat::SendState;
use chrono::TimeZone;

pub(super) const SCENES: Scenes<State> = &[
    ("chat-manager", chat_manager),
    ("chat-updates", chat_updates),
    ("chat-task", chat_task),
    ("chat-terminal", chat_terminal),
    ("chat-states", chat_states),
    ("chat-working", chat_working),
    ("chat-stopped", chat_stopped),
];

pub(crate) fn chat_manager(s: &mut State) {
    managers_scene(s, Some("demo-manager"));
    read_manager_files(s);
}

pub(crate) fn chat_task(s: &mut State) {
    chat_manager(s);
    s.open_task_in_pane(app::BoxRef::new("demo", "demo-worker-triage"));
}

pub(crate) fn chat_terminal(s: &mut State) {
    chat_manager(s);
    s.show_manager_in_pane(crate::features::shell::ManagerPaneTab::Terminal);
}

fn manager() -> app::BoxRef {
    app::BoxRef::new("demo", "demo-manager")
}

fn now() -> i64 {
    crate::features::usage::unix_now()
}

pub(crate) fn chat_states(s: &mut State) {
    chat_manager(s);
    s.show_sent_for_scene(&manager(), "Open a branch for it", SendState::Unconfirmed, false, now() - 30);
    let notice = Some(crate::features::chat::Notice::Unsent);
    s.show_composer_for_scene(&manager(), "", notice);
}

pub(crate) fn chat_working(s: &mut State) {
    chat_manager(s);
    if let Some(mut host) = s.edit_host_inventory("demo")
        && let Some(b) = host.boxes_mut().iter_mut().find(|b| b.id == "demo-manager")
    {
        b.runtime = serde_json::from_value(serde_json::json!({"state": "ready", "runtimeState": "running",
            "agentStatus": {"sessions": [{"primary": true, "execStatus": "running",
                "programStatus": {"state": "working", "msg": "Running the acceptance tests"}}]}}))
        .unwrap_or_default();
    }
    s.open_task_in_pane(app::BoxRef::new("demo", "demo-worker-triage"));
    s.show_sent_for_scene(&manager(), "Skip the Windows runner", SendState::Sent, true, now() - 20);
    s.show_composer_for_scene(&manager(), "Does it also fail with one empty tag?", None);
}

pub(crate) fn chat_stopped(s: &mut State) {
    chat_manager(s);
    if let Some(mut host) = s.edit_host_inventory("demo")
        && let Some(b) = host.boxes_mut().iter_mut().find(|b| b.id == "demo-manager")
    {
        b.runtime.runtime_state = Some("stopped".into());
    }
}

/// A second in this computer's time, on a fixed day.
fn at(day: u32, hour: u32, minute: u32) -> i64 {
    chrono::Local.with_ymd_and_hms(2026, 12, day, hour, minute, 0).single().map_or(0, |t| t.timestamp())
}

fn record(id: &str, event: &str, second: i64, payload: serde_json::Value) -> HookRecord {
    let created = chrono::DateTime::from_timestamp(second, 0)
        .unwrap_or_default()
        .to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    serde_json::from_value(serde_json::json!({
        "id": id, "event": event, "canonicalEvent": event, "createdAt": created, "terminalId": "exec-1", "payload": payload,
    }))
    .expect("a hook record")
}

/// One turn: the prompt, a tool call or none, the reply, and its end.
fn turn(out: &mut Vec<HookRecord>, n: usize, second: i64, prompt: &str, tool: Option<&str>, reply: &str) {
    let id = |part: &str| format!("evt-{n}-{part}");
    let p = format!("prompt-{n}");
    out.push(record(
        &id("prompt"),
        "UserPromptSubmit",
        second,
        serde_json::json!({ "prompt": prompt, "prompt_id": p }),
    ));
    if let Some(command) = tool {
        let call = serde_json::json!({ "prompt_id": p, "tool_name": "Bash", "tool_use_id": format!("tool-{n}"),
            "tool_input": { "command": command } });
        out.push(record(&id("pre"), "PreToolUse", second + 2, call.clone()));
        let mut done = call;
        done["tool_response"] = serde_json::json!({ "stdout": "ok", "stderr": "" });
        out.push(record(&id("post"), "PostToolUse", second + 4, done));
    }
    let message = serde_json::json!({ "prompt_id": p, "message_id": format!("msg-{n}"), "index": 0, "final": true, "delta": reply });
    out.push(record(&id("say"), "MessageDisplay", second + 6, message));
    out.push(record(
        &id("stop"),
        "Stop",
        second + 6,
        serde_json::json!({ "prompt_id": p, "last_assistant_message": reply }),
    ));
}

fn update(name: &str) -> String {
    format!(
        "<task-notification>\n<task-id>task-1</task-id>\n<status>completed</status>\n<summary>Background command \"{name}\" completed (exit code 0)</summary>\n</task-notification>"
    )
}

pub(crate) fn chat_updates(s: &mut State) {
    managers_scene(s, Some("demo-manager"));
    let mut records = Vec::new();
    turn(
        &mut records,
        0,
        at(15, 18, 20),
        "Keep the review queue moving overnight. Don\u{2019}t merge anything without me",
        None,
        "Will do. I\u{2019}ll have a report for you by 06:00.",
    );
    let said = [
        "Still waiting on CI for #418",
        "CI passed on #418",
        "CI passed on #421",
        "Wrote Review queue, Tuesday",
        "Nudge reviews finished. 3 people asked",
    ];
    // 38 updates from 18:24 to 07:52.
    let (start, end) = (at(15, 18, 24), at(16, 7, 52));
    for i in 0..38 {
        let second = start + (end - start) * i as i64 / 37;
        let text =
            if i >= 33 { said[i - 33].to_owned() } else { format!("Checked the review queue: {} open", 12 - i % 5) };
        turn(&mut records, i + 1, second, &update("Nudge reviews"), None, &text);
    }
    turn(
        &mut records,
        50,
        at(16, 8, 40),
        "Morning. What\u{2019}s ready to merge?",
        Some("gh pr list --state open"),
        "Two are ready: **#418** and **#421**. Both are approved and CI is green.\n\n#415 still needs a second review, so I\u{2019}ve left it.",
    );
    let manager = app::BoxRef::new("demo", "demo-manager");
    s.show_chat_for_scene(&manager, records);
    // The task it started overnight sits where it started it.
    if let Some(mut host) = s.edit_host_inventory("demo")
        && let Some(b) = host.boxes_mut().iter_mut().find(|b| b.id == "demo-worker-triage")
    {
        let started = chrono::DateTime::from_timestamp(at(16, 2, 10), 0).unwrap_or_default();
        b.created_at = Some(started.to_rfc3339_opts(chrono::SecondsFormat::Secs, true));
    }
    let key = crate::features::chat::fold::items(
        s.chat_conversation(&manager).map(|c| c.turns()).unwrap_or_default(),
        &[],
        &[],
    )
    .iter()
    .find(|i| matches!(i, crate::features::chat::Item::Updates { .. }))
    .map(|i| i.key().to_owned());
    if let Some(key) = key {
        s.toggle_chat_item(&manager, &key);
    }
}
