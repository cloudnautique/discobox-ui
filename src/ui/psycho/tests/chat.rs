//! The chat's view (Act 6, slice 2): what it says and offers, and what its controls do.

use super::*;
use crate::features::shell::{ManagerPaneTab, ManagerTab, PaneShows};

fn manager_chat() -> State {
    let mut s = State::new(vec![crate::hosts::demo()], Default::default());
    crate::scenes::act6_chat::chat_manager(&mut s);
    s
}

fn updates() -> State {
    let mut s = State::new(vec![crate::hosts::demo()], Default::default());
    crate::scenes::act6_chat::chat_updates(&mut s);
    s
}

#[test]
fn scene_chat_manager() {
    let a11y = scene(manager_chat());
    says(
        &a11y,
        &[
            "Conversation with terraform-manager",
            "You, ",
            ": Reply with exactly the word: ready",
            "Ran a command, collapsed",
            "Tea is a drink made by steeping dried leaves in hot water.",
            "Different clouds have different shapes and heights",
            "Open terminal",
        ],
    );
    // The demo's conversation ended just now, not on the day it was recorded.
    never_says(&a11y, &["January 2000", "Jan 2000"]);
    // Read only: nothing here sends.
    never_says(&a11y, &["chat-send", "chat-stop", "Agent terminal"]);
}

/// The chat with the summary beside it (SPEC §2): its tasks, schedule, latest report and repository.
#[test]
fn scene_chat_manager_has_the_summary_beside_it() {
    let s = manager_chat();
    assert_eq!(s.pane_shows(), Some(PaneShows::Summary));
    let a11y = scene(s);
    says(&a11y, &["Summary", "Tasks", "Triage 4 new issues", "Scheduled", "Latest report", "Repository"]);
    never_says(&a11y, &["Overview", "Jobs", "Open the panel"]);
}

#[test]
fn scene_chat_task() {
    let mut s = State::new(vec![crate::hosts::demo()], Default::default());
    crate::scenes::act6_chat::chat_task(&mut s);
    assert_eq!(s.pane_shows(), Some(PaneShows::Task));
    assert_eq!(s.selection.selected().cloned(), Some(BoxRef::new("demo", "demo-manager")), "the chat stays");
    let a11y = scene(s);
    says(&a11y, &["Conversation with terraform-manager", "Triage 4 new issues", "Activity", "Terminal", "Changes"]);
    says(&a11y, &["Back to the summary"]);
}

#[test]
fn scene_chat_terminal() {
    let mut s = State::new(vec![crate::hosts::demo()], Default::default());
    crate::scenes::act6_chat::chat_terminal(&mut s);
    assert_eq!(s.pane_shows(), Some(PaneShows::Manager(ManagerPaneTab::Terminal)));
    assert!(s.shell.terminals_showing(&s.view()));
    let a11y = scene(s);
    says(&a11y, &["Conversation with terraform-manager", "Terminal", "Files", "Services", "Details"]);
    says(&a11y, &["Back to the summary"]);
}

#[test]
fn scene_chat_updates() {
    let a11y = scene(updates());
    says(
        &a11y,
        &[
            "38 updates overnight, 18:24 to 07:52, expanded",
            "Nudge reviews finished. 3 people asked",
            "Show 33 earlier",
            "Triage 4 new issues",
            "Morning. What\u{2019}s ready to merge?",
            "Ran a command, collapsed",
        ],
    );
    // Five rows show; the oldest wait behind *Show 33 earlier*.
    never_says(&a11y, &["Checked the review queue"]);
}

/// Showing more of a fold grows the thread while it follows its newest line; the fold's own line
/// stays in sight to close it. 822 is the height left on macOS under its titlebar strip, where
/// the line used to go above the chat and a press on it landed on the header.
#[test]
fn a_fold_opens_shows_earlier_rows_and_closes() {
    for height in [850.0, 822.0, 700.0] {
        let mut rt = Runtime::new(updates(), crate::ui::view, (1320.0, height), Env::new(true, 1.0));
        rt.frame(0.0);
        let more = key_starting(&rt, "chat-earlier-").expect("Show 33 earlier");
        press(&mut rt, &more);
        let a11y = rt.a11y_json();
        says(&a11y, &["Show 28 earlier", "Checked the review queue"]);
        let toggle = key_starting(&rt, "chat-toggle-updates-").expect("the fold");
        let (scroll, line) = (rect(&rt, "chat-scroll"), rect(&rt, &toggle));
        assert!(line[1] >= scroll[1] - 0.5, "{height}: the fold's line {line:?} is above the chat {scroll:?}");
        press(&mut rt, &toggle);
        says(&rt.a11y_json(), &["38 updates overnight, 18:24 to 07:52, collapsed"]);
        never_says(&rt.a11y_json(), &["Nudge reviews finished"]);
    }
}

/// Where the element keyed `key` is drawn: x, y, width, height.
fn rect(rt: &Runtime<State>, key: &str) -> [f32; 4] {
    let e = rt.elements().into_iter().find(|e| e.key.as_deref() == Some(key)).unwrap_or_else(|| panic!("no {key}"));
    e.rect
}

#[test]
fn a_tool_run_opens_to_its_calls() {
    let mut rt = runtime(manager_chat());
    rt.frame(1.0);
    let toggle = rt
        .elements()
        .into_iter()
        .filter_map(|e| e.key)
        .find(|k| k.starts_with("chat-toggle-") && !k.contains("updates"))
        .expect("a tool run");
    press(&mut rt, &toggle);
    says(&rt.a11y_json(), &["Ran a command, expanded", "echo one; sleep 3; echo two", "Bash"]);
}

#[test]
fn open_terminal_shows_the_managers_terminal_and_a_task_row_opens_the_task() {
    let mut rt = runtime(manager_chat());
    press(&mut rt, "chat-open-terminal");
    assert_eq!(rt.state.manager_tab(), ManagerTab::Chat, "the chat stays");
    assert_eq!(rt.state.pane_shows(), Some(PaneShows::Manager(ManagerPaneTab::Terminal)));
    let mut rt = runtime(updates());
    press(&mut rt, "chat-task-demo-demo-worker-triage");
    // Beside the chat, not instead of it.
    assert_eq!(rt.state.selection.selected(), Some(&BoxRef::new("demo", "demo-manager")));
    assert_eq!(rt.state.pane_shows(), Some(PaneShows::Task));
    let task = rt.state.active_task().expect("the task in the pane");
    assert_eq!(task.target(), &BoxRef::new("demo", "demo-worker-triage"));
}

#[test]
fn the_chats_actions_act_only_on_what_the_open_chat_shows() {
    let mut s = updates();
    // Another manager's task, or a box that isn't a task of this one, opens nothing.
    for id in ["demo-ui", "demo-nothing"] {
        let text = format!(r#"{{"type":"chat","action":{{"op":"openTask","key":{{"host":"demo","box":"{id}"}}}}}}"#);
        crate::ui::psycho::apply(&mut s, json_action(&text), None);
        assert_eq!(s.selection.selected(), Some(&BoxRef::new("demo", "demo-manager")), "{id}");
    }
    // A report it doesn't have opens nothing.
    let text = r#"{"type":"chat","action":{"op":"openReport","path":"/etc/passwd"}}"#;
    crate::ui::psycho::apply(&mut s, json_action(text), None);
    assert_eq!(s.manager_tab(), ManagerTab::Chat);
    assert_eq!(s.pane_shows(), Some(PaneShows::Summary), "nothing opened in the pane");
    // Away from the chat, its actions do nothing.
    s.set_manager_tab(ManagerTab::Reports);
    crate::ui::psycho::apply(&mut s, json_action(r#"{"type":"chat","action":{"op":"openTerminal"}}"#), None);
    assert_eq!(s.manager_tab(), ManagerTab::Reports);
    assert_eq!(s.pane_shows(), Some(PaneShows::Summary));
    assert!(Action::decode(&json(r#"{"type":"chat","action":{"op":"send","text":"hi"}}"#)).is_err(), "no sending");
}

#[test]
fn the_sidebar_says_what_a_manager_last_said_to_you() {
    let a11y = scene(updates());
    says(&a11y, &["Two are ready: #418 and #421."]);
    assert_eq!(
        crate::ui::psycho::chat::first_sentence("## Two are ready: **#418** and #421. Both are green."),
        "Two are ready: #418 and #421."
    );
    assert_eq!(crate::ui::psycho::chat::first_sentence("v1.2 is out\nmore"), "v1.2 is out");
}

/// The recorded answer is two messages after a command, drawn as one reply that starts with tea:
/// the sidebar starts where the thread does, not at the last message.
#[test]
fn the_sidebar_line_starts_where_the_threads_last_reply_does() {
    let s = manager_chat();
    let h = s.hosts.find("demo").unwrap();
    let b = h.find("demo-manager").unwrap();
    let said = crate::ui::psycho::chat::said(&s, h, b).expect("it has answered");
    assert_eq!(said.text, "Tea is a drink made by steeping dried leaves in hot water.");
    let a11y = scene(s);
    says(&a11y, &["Tea is a drink made by steeping dried leaves in hot water."]);
}

/// A task's own task is the manager's too: the header counts it running and the Summary lists it,
/// from the one tree, and the pane may open it.
#[test]
fn the_header_and_the_summary_count_the_same_tasks() {
    let mut s = manager_chat();
    s.edit_host_inventory("demo")
        .unwrap()
        .boxes_mut()
        .iter_mut()
        .find(|b| b.id == "demo-ui")
        .unwrap()
        .parent_sandbox_id = Some("demo-worker-triage".into());
    let h = s.hosts.find("demo").unwrap();
    let b = h.find("demo-manager").unwrap();
    let summary = crate::ui::psycho::pane::model(&s, h, b, PaneShows::Summary, false, false).summary.unwrap();
    let listed: Vec<&str> = summary.tasks.iter().map(|t| t.item.key.id.as_str()).collect();
    // Under the manager, under its triage task, and under that one (`demo-api` is `demo-ui`'s).
    assert_eq!(listed, ["demo-worker-reviews", "demo-worker-triage", "demo-ui", "demo-api"]);
    let running = summary.tasks.iter().filter(|t| h.find(&t.item.key.id).unwrap().has_running_runtime()).count();
    assert!(running >= 2, "triage and demo-ui run");
    // With nothing waiting, the header's line counts the same tasks (asks come first otherwise).
    let tree = crate::features::managers::derive([h]);
    let workers = crate::ui::psycho::managers::workers(&tree, h, b);
    let (status, _) = crate::ui::psycho::managers::status(&s, h, b, workers, 0);
    assert_eq!(status, format!("{running} tasks running"));
}
