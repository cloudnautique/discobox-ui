//! Sending (SPEC §3 "Sending", §8 Chat) through a demo `State` with inline jobs: what is typed,
//! where, how often, and what the chat says of it. The demo answers; nothing reaches a box.

use super::send::{About, Notice, Outbox, SendState};
use crate::app::{BoxRef, State};
use crate::client::DemoClient;
use crate::client::flaky::{Log, Twist, Watched};
use crate::data::channel::Delivery;
use crate::features::chat::Composer;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};

fn demo() -> (State, Log, Arc<Mutex<Twist>>) {
    let mut s = State::new(vec![crate::hosts::demo()], Default::default());
    let log: Log = Default::default();
    let twist: Arc<Mutex<Twist>> = Default::default();
    for mut h in s.hosts.each_edit() {
        *h.client_mut() = Arc::new(Watched::new(DemoClient::new(true), log.clone(), twist.clone()));
    }
    s.jobs.set_inline(true);
    s.connect_all();
    for _ in 0..4 {
        s.tick(0.0);
    }
    s.select(manager());
    s.tick(1.0);
    s.tick(1.0);
    (s, log, twist)
}

fn manager() -> BoxRef {
    BoxRef::new("demo", "demo-manager")
}

/// What was typed, call by call, and to which box.
fn typed(log: &Log) -> Vec<(String, Value)> {
    log.lock().unwrap().iter().filter(|(op, _, _)| op == "ExecInput").map(|(_, b, t)| (b.clone(), t.clone())).collect()
}

/// Inline jobs answer on the next tick.
fn answer(s: &mut State) {
    let now = s.now + 0.5;
    s.tick(now);
}

fn write(s: &mut State, text: &str) {
    s.chat_draft_mut(&manager()).replace_text(text);
}

fn states(s: &State) -> Vec<SendState> {
    s.chat_outbox(&manager()).map(|o| o.items.iter().map(|i| i.state).collect()).unwrap_or_default()
}

#[test]
fn enter_sends_one_paste_and_enter_and_the_demo_manager_has_it() {
    let (mut s, log, _) = demo();
    assert_eq!(
        s.chat_composer(s.host("demo").unwrap(), s.find_box(&manager()).unwrap()),
        Composer::Ready { working: false }
    );
    write(&mut s, "Skip the Windows runner\nand say why");
    s.send_chat(&manager());
    answer(&mut s);
    assert_eq!(
        typed(&log),
        vec![(
            "demo-manager".to_owned(),
            json!([{ "text": "Skip the Windows runner\nand say why" }, { "key": "Enter" }])
        )]
    );
    assert_eq!(states(&s), vec![SendState::Sent], "its prompt came back");
    assert!(s.chat_outbox(&manager()).unwrap().draft.text.is_empty(), "the box is empty again");
    // Read again: the conversation has it, and shows it in its place.
    s.tick(200.0);
    s.tick(200.0);
    let c = s.chat_conversation(&manager()).unwrap();
    assert!(c.turns().iter().any(|t| t.prompt == "Skip the Windows runner\nand say why"));
    assert!(states(&s).is_empty(), "shown by the conversation now");
    // An empty box sends nothing.
    s.send_chat(&manager());
    answer(&mut s);
    assert_eq!(typed(&log).len(), 1);
}

/// SPEC §8: with a task open, the message still goes to the manager's box.
#[test]
fn with_a_task_open_the_message_goes_to_the_manager_about_it() {
    let (mut s, log, _) = demo();
    s.open_task_in_pane(BoxRef::new("demo", "demo-worker-triage"));
    assert_eq!(s.chat_open_task(&manager()).map(|a| a.name), Some("Triage 4 new issues".to_owned()));
    write(&mut s, "Label the oldest first");
    s.send_chat(&manager());
    answer(&mut s);
    let sent = typed(&log);
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].0, "demo-manager", "to the manager, never the task");
    assert_eq!(
        sent[0].1[0]["text"],
        "About task \"Triage 4 new issues\" (box demo-worker-triage):\nLabel the oldest first"
    );
    // ✕ on the chip: the next message goes without it.
    s.leave_task_off_chat(&manager());
    write(&mut s, "And the rest");
    s.send_chat(&manager());
    answer(&mut s);
    assert_eq!(typed(&log)[1].1[0]["text"], "And the rest");
}

/// SPEC §8: unsent text in the terminal, and nothing is sent.
#[test]
fn unsent_text_in_its_terminal_stops_the_send_and_keeps_the_message() {
    let (mut s, log, twist) = demo();
    *twist.lock().unwrap() = Twist::Draft;
    write(&mut s, "Ship it");
    s.send_chat(&manager());
    answer(&mut s);
    assert!(typed(&log).is_empty(), "nothing is sent");
    let outbox = s.chat_outbox(&manager()).unwrap();
    assert_eq!(outbox.notice, Some(Notice::Unsent));
    assert_eq!(outbox.draft.text, "Ship it", "back in the box");
    assert!(outbox.items.is_empty());
    assert_eq!(s.chat_composer(s.host("demo").unwrap(), s.find_box(&manager()).unwrap()), Composer::Unsent);
    // Sending again checks again: once the prompt is clear it goes.
    *twist.lock().unwrap() = Twist::None;
    s.send_chat(&manager());
    answer(&mut s);
    assert_eq!(typed(&log).len(), 1);
    assert_eq!(s.chat_outbox(&manager()).unwrap().notice, None);
}

/// SPEC §8: a dropped connection while sending says *Not confirmed*, and one message is sent in
/// total until the person sends it again.
#[test]
fn a_dropped_connection_is_not_confirmed_and_is_sent_once() {
    let (mut s, log, twist) = demo();
    *twist.lock().unwrap() = Twist::DropWait;
    write(&mut s, "Open a branch for it");
    s.send_chat(&manager());
    answer(&mut s);
    assert_eq!(states(&s), vec![SendState::Unconfirmed]);
    for t in [5.0, 20.0, 60.0] {
        s.tick(t);
    }
    assert_eq!(typed(&log).len(), 1, "never sent again by itself");
    // *Send again* is the person's.
    *twist.lock().unwrap() = Twist::None;
    let id = s.chat_outbox(&manager()).unwrap().items[0].id;
    s.send_chat_again(&manager(), id);
    answer(&mut s);
    assert_eq!(typed(&log).len(), 2);
    assert_eq!(states(&s), vec![SendState::Sent]);
    // A sent message can't be sent again.
    s.send_chat_again(&manager(), id);
    answer(&mut s);
    assert_eq!(typed(&log).len(), 2);
}

/// A 409 starts a stopped box: the message wasn't delivered, and the chat says the box is
/// starting. Nothing is retried.
#[test]
fn a_closed_terminal_says_it_is_starting_and_is_not_retried() {
    let (mut s, log, twist) = demo();
    *twist.lock().unwrap() = Twist::Closed;
    write(&mut s, "hello");
    s.send_chat(&manager());
    answer(&mut s);
    assert_eq!(states(&s), vec![SendState::Starting]);
    s.tick(30.0);
    assert_eq!(typed(&log).len(), 1);
}

#[test]
fn a_stopped_or_blocked_manager_takes_no_message() {
    for state in ["stopped", "question", "auth"] {
        let (mut s, log, _) = demo();
        {
            let mut host = s.edit_host_inventory("demo").unwrap();
            let b = host.boxes_mut().iter_mut().find(|b| b.id == "demo-manager").unwrap();
            b.runtime = serde_json::from_value(if state == "stopped" {
                json!({"state": "ready", "runtimeState": "stopped"})
            } else {
                json!({"state": "ready", "runtimeState": "running", "agentStatus": {"sessions": [
                    {"primary": true, "execStatus": "running", "programStatus": {"state": "blocked", "kind": state}}]}})
            })
            .unwrap();
        }
        let composer = s.chat_composer(s.host("demo").unwrap(), s.find_box(&manager()).unwrap());
        let want = match state {
            "stopped" => Composer::Stopped,
            "question" => Composer::Question,
            _ => Composer::SignIn,
        };
        assert_eq!(composer, want);
        write(&mut s, "anything");
        let before = log.lock().unwrap().len();
        s.send_chat(&manager());
        s.stop_chat(&manager());
        let asked: Vec<String> = log.lock().unwrap()[before..].iter().map(|(op, _, _)| op.clone()).collect();
        assert!(asked.is_empty(), "{state}: {asked:?}");
        assert!(!typed(&log).iter().any(|_| true), "{state}: nothing typed");
    }
}

/// *Stop* sends Escape once, and the turn closes when the program goes idle.
#[test]
fn stop_is_escape_once_and_the_turn_closes_on_idle() {
    let (mut s, log, _) = demo();
    write(&mut s, "Run the long tests");
    s.send_chat(&manager());
    answer(&mut s);
    s.tick(300.0);
    s.tick(300.0);
    assert!(s.chat_conversation(&manager()).unwrap().working(), "its prompt is open");
    s.stop_chat(&manager());
    answer(&mut s);
    assert!(s.chat_outbox(&manager()).unwrap().stopping, "until the turn closes");
    s.stop_chat(&manager());
    answer(&mut s);
    let escapes = typed(&log).into_iter().filter(|(_, t)| *t == json!([{ "key": "Escape" }])).count();
    assert_eq!(escapes, 1, "once");
    s.tick(400.0);
    s.tick(400.0);
    let c = s.chat_conversation(&manager()).unwrap();
    assert!(!c.working(), "closed on idle, with no Stop hook");
    assert!(!s.chat_outbox(&manager()).unwrap().stopping);
}

fn about() -> About {
    About { name: "Reproduce #409".into(), id: "box-4".into() }
}

#[test]
fn a_reconnect_retires_a_message_in_flight_and_its_prompt_still_counts() {
    let mut outbox = Outbox::default();
    let wire = outbox.push(1, "Skip it".into(), Some(about()), 100, true, 7);
    assert_eq!(wire, "About task \"Reproduce #409\" (box box-4):\nSkip it");
    outbox.retire(7);
    assert_eq!(outbox.items[0].state, SendState::Sending, "same connection: still in flight");
    outbox.retire(8);
    assert_eq!(outbox.items[0].state, SendState::Unconfirmed);
    // An answer from the old connection changes nothing.
    outbox.delivered(1, 8, Delivery::Unconfirmed { after: None });
    assert_eq!(outbox.items[0].state, SendState::Unconfirmed);
    // Its prompt read later, after it was sent: sent after all, and shown by the conversation.
    let mut thread = super::thread::tests_support::mine_turn("evt-9", &wire, 101);
    outbox.reconcile(std::slice::from_ref(&thread));
    assert!(outbox.items.is_empty());
    assert!(outbox.sent_while_working("evt-9"));
    // A prompt from before it was sent isn't it.
    let mut outbox = Outbox::default();
    outbox.push(2, "again".into(), None, 200, false, 1);
    outbox.delivered(2, 1, Delivery::Unconfirmed { after: None });
    thread = super::thread::tests_support::mine_turn("evt-1", "again", 150);
    outbox.reconcile(std::slice::from_ref(&thread));
    assert_eq!(outbox.items[0].state, SendState::Unconfirmed);
}

#[test]
fn the_chip_reads_back_from_a_prompt() {
    let line = about().line();
    assert_eq!(About::read(&format!("{line}\nSkip it")), Some(("Reproduce #409".to_owned(), "Skip it".to_owned())));
    assert_eq!(About::read("About the weather"), None);
    // A closed chip stays closed for that task, and comes back for another.
    let mut outbox = Outbox::default();
    outbox.about_off = Some("box-4".into());
    assert_eq!(outbox.about(Some(about())), None);
    outbox.about_off = Some("box-5".into());
    assert_eq!(outbox.about(Some(about())), Some(about()));
}
