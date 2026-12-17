//! What an open task shows: its files, changes and services.

use super::*;

/// The key of a worker's port's Open button: the box and the port it was drawn for.
fn port_open(b: &BoxRef, port: u16) -> String {
    format!("port-{port}-false{}/open", crate::ui::bound::suffix(&[&b.host, &b.id, &port.to_string(), "tcp"]))
}

#[test]
fn task_changes_uses_the_box_diff_and_reads_saved_output_after_stop() {
    use crate::features::task_rail::{Changes, TaskTab};
    use rune::{Env, Runtime};

    // The fixture uses the same server-shaped client path without opening a connection.
    let (mut s, client) = live_terminal_fixture_with_prefs(Prefs::default());
    let lead = r("demo-ui");
    let child = r("demo-api");
    s.open_lead(lead.clone());
    s.open_task(child.clone());
    s.pick_task_tab(TaskTab::Changes);
    settle_terminal(&mut s);
    assert!(!client.operations(&child.id).contains(&Operation::OpenTool));

    s.box_action(&child, "start", None);
    settle_terminal(&mut s);
    let changes = |s: &State| match &s.task_rail.pane().unwrap().changes {
        Changes::Session(session) => session.screen.clone().unwrap(),
        _ => panic!("expected a diff session"),
    };
    assert!(changes(&s).lines.iter().any(|line| line == "+ Verify API pagination."));
    assert!(s.extras.session.is_none());
    assert_eq!(s.selection.selected(), Some(&lead));

    let mut rt = Runtime::new(s, crate::ui::view, (1320.0, 850.0), Env::new(true, 1.0));
    rt.frame(1.0);
    assert!(rt.find("task-changes-session").is_some());
    rt.state.box_action(&child, "stop", None);
    settle_terminal(&mut rt.state);
    rt.state.close_task_pane();
    rt.state.open_task(child.clone());
    rt.state.pick_task_tab(TaskTab::Changes);
    settle_terminal(&mut rt.state);
    assert!(changes(&rt.state).exited);
    assert_eq!(client.operations(&child.id).iter().filter(|op| **op == Operation::OpenTool).count(), 1);
    rt.frame(1.1);
    assert!(rt.find(&super::task_rail::start_key(&rt)).is_some());
    assert!(rt.find("task-changes-session").is_some());
}

#[test]
fn task_services_opens_and_copies_the_workers_ports() {
    use crate::features::services::Slot;
    use crate::features::task_rail::TaskTab;
    use rune::{Env, Runtime};

    let (mut s, client) = live_terminal_fixture_with_prefs(Prefs::default());
    let lead = r("demo-ui");
    let child = r("demo-api");
    s.open_lead(lead.clone());
    s.open_task(child.clone());
    s.pick_task_tab(TaskTab::Services);
    settle_terminal(&mut s);
    assert!(!client.operations(&child.id).iter().any(|op| matches!(op, Operation::Sandbox | Operation::Services)));
    assert!(s.services_in(Slot::Task).ports().next().is_none());

    s.box_action(&child, "start", None);
    settle_terminal(&mut s);
    let task_services = s.services_in(Slot::Task);
    assert!(task_services.is_for(&child.host, &child.id));
    assert_eq!(task_services.rows().len(), 2);
    let task_http = task_services.ports().find(|f| f.report.port == 5173).unwrap().address();
    let task_tcp = task_services.ports().find(|f| f.report.port == 5432).unwrap();
    let task_address = task_tcp.address();
    let task_https = task_tcp.url("https").unwrap();
    assert!(s.services.workspace().is_for(&lead.host, &lead.id));
    assert_ne!(task_http, s.services.workspace().ports().find(|f| f.report.port == 5173).unwrap().address());

    let mut rt = Runtime::new(s, crate::ui::view, (1320.0, 850.0), Env::new(true, 1.0));
    let clipboard = rune::clipboard::memory();
    rt.use_clipboard(&clipboard);
    rt.frame(1.0);
    let click = |rt: &mut Runtime<State>, key: &str, at| {
        let (x, y) = rt.find(key).unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(at);
    };
    click(&mut rt, &port_open(&child, 5173), 1.01);
    assert_eq!(rt.take_url_requests(), [task_http]);
    click(&mut rt, &port_open(&child, 5432), 1.02);
    assert!(rt.popup_menu().unwrap().find("copy").is_some());
    rt.resolve_popup(Some("https")).unwrap();
    rt.frame(1.03);
    assert_eq!(rt.take_url_requests(), [task_https]);
    click(&mut rt, &port_open(&child, 5432), 1.04);
    rt.resolve_popup(Some("copy")).unwrap();
    rt.frame(1.05);
    assert_eq!(clipboard.content().unwrap().text(), task_address);
    assert_eq!(rt.state.selection.selected(), Some(&lead));

    rt.state.box_action(&child, "stop", None);
    settle_terminal(&mut rt.state);
    assert_eq!(rt.state.services_in(Slot::Task).rows().len(), 2);
    assert!(rt.state.services_in(Slot::Task).ports().next().is_none());
    assert!(!rt.state.find_box(&child).unwrap().has_running_runtime());
    rt.invalidate();
    rt.frame(1.1);
    assert!(rt.find(&super::task_rail::start_key(&rt)).is_some());
}

#[test]
fn task_services_say_finding_ports_until_the_workers_services_arrive() {
    use crate::features::services::Slot;
    use crate::features::task_rail::TaskTab;
    use rune::{Env, Runtime};

    let (mut s, _client) = live_terminal_fixture_with_prefs(Prefs::default());
    let child = r("demo-api");
    s.open_lead(r("demo-ui"));
    s.box_action(&child, "start", None);
    settle_terminal(&mut s);
    s.open_task(child.clone());
    s.pick_task_tab(TaskTab::Services);
    settle_terminal(&mut s);
    // Reopen the worker's pane with the services read still in flight. Its forwards come
    // back at once; its services take a round trip.
    s.close_task_pane();
    s.tick(2.0);
    s.open_task(child.clone());
    s.pick_task_tab(TaskTab::Services);
    s.jobs.set_inline(false);
    s.tick(3.0);
    assert!(s.services_in(Slot::Task).reading());
    assert!(s.services_in(Slot::Task).ports().next().is_some());

    let mut rt = Runtime::new(s, crate::ui::view, (1320.0, 850.0), Env::new(true, 1.0));
    rt.frame(3.0);
    let tree = rt.a11y_json();
    assert!(tree.contains("Finding ports…"), "no loading state while the services read is in flight");
    assert!(!tree.contains("Other ports"), "ports listed before their services arrived");
    assert!(rt.find("reconnect-ports").is_none());

    rt.state.jobs.set_inline(true);
    // The read started above is still on its own thread: wait for its answer, not for ticks.
    tick_until(&mut rt.state, "the services read", |s| !s.services_in(Slot::Task).reading());
    settle_terminal(&mut rt.state);
    rt.invalidate();
    rt.frame(4.0);
    let tree = rt.a11y_json();
    assert!(!tree.contains("Finding ports…"));
    assert!(tree.contains("Development server"));
    assert!(rt.find(&port_open(&child, 5173)).is_some());

    // Opening the desktop relists the services for a fresh key. The rows on screen stay up
    // while that read is in flight.
    rt.state.jobs.set_inline(false);
    rt.state.open_desktop_in(Slot::Task, child.clone());
    rt.state.tick(5.0);
    assert!(rt.state.services_in(Slot::Task).reading());
    assert!(rt.state.services_in(Slot::Task).desktop_access().is_none(), "the relist forgot the old key");
    rt.invalidate();
    rt.frame(5.0);
    let tree = rt.a11y_json();
    assert!(!tree.contains("Finding ports…"), "a relist flashed the loading state");
    assert!(rt.find(&port_open(&child, 5173)).is_some());
}

#[test]
fn task_files_open_preview_and_stage_worker_files() {
    use crate::features::task_rail::TaskTab;
    use rune::{Env, Key, KeyEvent, Mods, Runtime};

    let mut s = demo();
    let lead = r("demo-ui");
    let child = r("demo-api");
    s.open_lead(lead.clone());
    s.open_task(child.clone());
    s.pick_task_tab(TaskTab::Files);
    settle_terminal(&mut s);
    assert!(!s.find_box(&child).unwrap().has_running_runtime());
    assert!(s.files.identity().is_none());

    s.box_action(&child, "start", None);
    settle_terminal(&mut s);
    assert_eq!(s.files.directory(), "/workspace/pagination");
    assert!(s.terminal().is_some());
    assert!(s.terminal_in(crate::features::terminals::Slot::Task).is_none());

    let mut rt = Runtime::new(s, crate::ui::view, (1320.0, 850.0), Env::new(true, 1.0));
    rt.on_key = Some(crate::on_key);
    rt.frame(1.0);
    let (x, y) = rt.find("file-/workspace/pagination/src").unwrap();
    rt.pointer_move(x, y);
    for _ in 0..2 {
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
    }
    rt.frame(1.1);
    settle_terminal(&mut rt.state);
    assert_eq!(rt.state.files.directory(), "/workspace/pagination/src");
    rt.invalidate();
    rt.frame(1.2);
    let path = "/workspace/pagination/src/main.rs";
    let (x, y) = rt.find(&format!("file-{path}")).unwrap();
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(1.21);
    rt.key(KeyEvent { key: Key::Text(" ".into()), mods: Mods::default() });
    rt.frame(1.22);
    settle_terminal(&mut rt.state);
    assert!(rt.state.files.preview.as_ref().unwrap().document().is_some());
    rt.state.close_file_preview();

    rt.state.hover_file_drag(path, true, 1.3);
    let due = rt.state.file_drag_wake().unwrap();
    rt.state.tick(due);
    rt.state.tick(due);
    let staged = rt.state.file_drag_item(path).unwrap();
    assert!(std::fs::read_to_string(&staged.paths()[0]).unwrap().contains("Hello from a task"));
    rt.state.box_action(&r("demo-api"), "stop", None);
    settle_terminal(&mut rt.state);
    assert_eq!(rt.state.files.directory(), "/workspace/pagination/src");
    assert_eq!(rt.state.files.entries[0].path, path);
    assert!(rt.state.files.is_saved());
    assert!(!rt.state.files.can_transfer());
    rt.invalidate();
    rt.frame(2.0);
    assert!(rt.a11y_json().contains("Saved file listing · Read only"));
    let (x, y) = rt.find(&format!("file-{path}")).expect("what it last listed stays up");
    // Read only: a saved row takes neither the keyboard nor a press.
    let row = rt.elements().into_iter().find(|e| e.key.as_deref() == Some(&format!("file-{path}"))).unwrap();
    assert!(row.disabled && !row.focusable);
    for _ in 0..2 {
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
    }
    rt.frame(2.1);
    assert!(rt.state.files.selected.is_empty() && rt.state.files.preview.is_none());
    rt.state.close_task_pane();
    settle_terminal(&mut rt.state);
    assert!(rt.state.files.identity().is_none());
    assert!(rt.state.files.entries.is_empty());
    assert_eq!(rt.state.selection.selected(), Some(&lead));
}
