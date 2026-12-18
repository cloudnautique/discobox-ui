//! The chat's reads through a demo `State` with inline jobs: what is read, when, and what is never
//! sent.

use crate::app::{BoxRef, State};
use crate::client::{Client, DemoClient, Operation, Request};
use crate::features::shell::ManagerTab;
use std::sync::{Arc, Mutex};

/// The demo, recording every operation asked of it and every reach for a terminal.
struct Watched {
    inner: DemoClient,
    ops: Arc<Mutex<Vec<Operation>>>,
    terminals: Arc<Mutex<u32>>,
}

impl Client for Watched {
    fn perform(&self, request: &Request) -> crate::client::Result<Vec<u8>> {
        self.ops.lock().unwrap().push(request.operation);
        self.inner.perform(request)
    }

    fn terminal_transport(&self) -> Option<&crate::net::transport::Transport> {
        *self.terminals.lock().unwrap() += 1;
        None
    }

    fn is_demo(&self) -> bool {
        true
    }
}

type Ops = Arc<Mutex<Vec<Operation>>>;

fn demo(stopped: bool) -> (State, Ops, Arc<Mutex<u32>>) {
    let mut s = State::new(vec![crate::hosts::demo()], Default::default());
    let ops: Ops = Default::default();
    let terminals: Arc<Mutex<u32>> = Default::default();
    for mut h in s.hosts.each_edit() {
        *h.client_mut() =
            Arc::new(Watched { inner: DemoClient::new(true), ops: ops.clone(), terminals: terminals.clone() });
    }
    s.jobs.set_inline(true);
    // A stopped manager's chat is read only once it is open: nothing reads it in the background.
    s.prefs.discobox_refresh_policy.manual = stopped;
    s.connect_all();
    for _ in 0..4 {
        s.tick(0.0);
    }
    if stopped {
        let mut host = s.edit_host_inventory("demo").unwrap();
        let b = host.boxes_mut().iter_mut().find(|b| b.id == "demo-manager").unwrap();
        b.runtime = serde_json::from_str(r#"{"state":"ready","runtimeState":"stopped"}"#).unwrap();
    }
    (s, ops, terminals)
}

fn manager() -> BoxRef {
    BoxRef::new("demo", "demo-manager")
}

fn count(ops: &Ops, op: Operation) -> usize {
    ops.lock().unwrap().iter().filter(|o| **o == op).count()
}

#[test]
fn a_manager_opens_on_its_chat_and_reads_its_conversation() {
    let (mut s, ops, _) = demo(false);
    s.select(manager());
    assert_eq!(s.manager_tab(), ManagerTab::Chat);
    s.tick(1.0);
    s.tick(1.0);
    let c = s.chat_conversation(&manager()).expect("read");
    assert!(c.loaded() && !c.turns().is_empty());
    assert!(count(&ops, Operation::HarnessHooks) >= 1);
    // The open, running manager then walks /wait from its newest second.
    s.tick(100.0);
    s.tick(100.0);
    assert!(count(&ops, Operation::HookWait) >= 1, "{:?}", ops.lock().unwrap());
    // Its terminal opens beside the chat, which stays.
    s.show_manager_in_pane(crate::features::shell::ManagerPaneTab::Terminal);
    assert_eq!(s.manager_tab(), ManagerTab::Chat);
    assert_eq!(
        s.pane_shows(),
        Some(crate::features::shell::PaneShows::Manager(crate::features::shell::ManagerPaneTab::Terminal))
    );
}

#[test]
fn opening_a_stopped_managers_chat_sends_no_start_attach_or_input() {
    let (mut s, ops, terminals) = demo(true);
    assert_eq!(count(&ops, Operation::HarnessHooks), 0);
    *terminals.lock().unwrap() = 0;
    s.select(manager());
    assert_eq!(s.manager_tab(), ManagerTab::Chat);
    for t in [1.0, 2.0, 30.0, 100.0, 1_000.0] {
        s.tick(t);
        s.tick(t);
    }
    let seen = ops.lock().unwrap().clone();
    assert!(seen.contains(&Operation::HarnessHooks), "it was read: {seen:?}");
    assert_eq!(count(&ops, Operation::HarnessHooks), 1, "once: a stopped manager is not read again");
    for never in
        [Operation::ExecInput, Operation::HookWait, Operation::BoxAction, Operation::NewShell, Operation::Watch]
    {
        assert!(!seen.contains(&never), "{never:?} in {seen:?}");
    }
    assert_eq!(*terminals.lock().unwrap(), 0, "no terminal was reached for");
    assert!(s.chat_conversation(&manager()).unwrap().loaded());
}

#[test]
fn an_answer_for_an_earlier_connection_is_dropped_and_the_chat_starts_over() {
    let (mut s, _, _) = demo(false);
    s.select(manager());
    s.tick(1.0);
    let before = s.chat_conversation(&manager()).unwrap().revision();
    assert!(before > 0);
    // A read in flight, then the connection is replaced: its answer belongs to no one.
    s.jobs.set_inline(false);
    s.tick(50.0);
    s.retry("demo");
    s.jobs.set_inline(true);
    s.tick(51.0);
    for _ in 0..4 {
        s.tick(52.0);
    }
    let c = s.chat_conversation(&manager()).unwrap();
    assert!(c.loaded(), "read again on the new connection");
}

#[test]
fn every_other_manager_is_read_for_its_sidebar_line_but_never_walked() {
    let (mut s, ops, _) = demo(false);
    s.tick(1.0);
    s.tick(1.0);
    assert!(s.chat_conversation(&manager()).is_some_and(|c| c.loaded()), "read with nothing open");
    s.tick(500.0);
    s.tick(500.0);
    assert_eq!(count(&ops, Operation::HookWait), 0, "only the open chat walks /wait");
    assert!(count(&ops, Operation::HarnessHooks) >= 2, "read again as pages");
    // Manual refresh stops them.
    s.prefs.discobox_refresh_policy.manual = true;
    let n = count(&ops, Operation::HarnessHooks);
    s.tick(5_000.0);
    s.tick(5_000.0);
    assert_eq!(count(&ops, Operation::HarnessHooks), n);
}

#[test]
fn folds_and_tool_runs_open_by_the_key_they_were_drawn_with() {
    let (mut s, _, _) = demo(false);
    s.select(manager());
    s.tick(1.0);
    let target = manager();
    s.toggle_chat_item(&target, "tools-a");
    assert!(s.chat_conversation(&target).unwrap().is_open("tools-a"));
    s.show_earlier_updates(&target, "updates-a");
    assert_eq!(s.chat_conversation(&target).unwrap().shown("updates-a"), 10);
    s.toggle_chat_item(&target, "tools-a");
    assert!(!s.chat_conversation(&target).unwrap().is_open("tools-a"));
}
