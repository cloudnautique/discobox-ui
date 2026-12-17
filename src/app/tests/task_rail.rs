//! The task rail's reads, terminal, files, changes and services, and what closes it.

use super::*;

/// The open task's *Start Box*, whose key ends in what it was drawn for.
pub(super) fn start_key(rt: &rune::Runtime<State>) -> String {
    let keys = rt.elements().into_iter().filter_map(|e| e.key);
    keys.into_iter().find(|k| k.starts_with("start-task~")).expect("Start Task in the rail")
}

#[test]
fn worker_approval_rolls_up_to_its_lead_and_opens_the_task_review() {
    use crate::client::events::{BoxEvent, Update};

    let client = Arc::new(DemoClient::new(false));
    let studio = Host::new("studio", "Studio", "demo://", true, client.clone());
    let mut s = connected(vec![demo_host("local", "This Computer"), studio], Prefs::default());
    s.prefs.approval_notifications_enabled = false;
    s.prefs.scope = Some("local".into());
    s.select(r("demo-ui"));

    let worker = BoxRef::new("studio", "demo-api");
    let lead = BoxRef::new("studio", "demo-ui");
    let generation = s.host("studio").unwrap().generation();
    let send = |s: &mut State, now| {
        let event: BoxEvent = serde_json::from_value(serde_json::json!({
            "projectId":"demo", "sandboxId":"demo-api", "parentSandboxId":"demo-ui",
            "name":"Review API pagination", "state":"ready", "displayState":"stopped", "runtimeState":"stopped"
        }))
        .unwrap();
        let update = Update::Upsert(Box::new(event));
        s.apply(Msg::Host(Scope::new("studio", generation), HostMsg::Events(update)), now);
        s.tick(now + 0.5);
        s.tick(now + 0.5);
    };
    assert_eq!(s.approvals.count(), 0);

    client.set_worker_approval_pending(true);
    send(&mut s, 0.1);
    assert_eq!(s.active_host().unwrap().id(), "local");
    assert_eq!(s.approvals.count(), 1);
    assert_eq!(s.approvals.count_for_box("local", &worker.id), 0);
    assert_eq!(s.approvals.count_for_box(&lead.host, &lead.id), 0);

    s.prefs.scope = None;
    let family = s.inbox_families().into_iter().find(|f| f.lead.key() == ("studio", "demo-ui")).unwrap();
    assert_eq!(family.state(), crate::work::WorkState::NeedsYou);
    let source = family.status_source();
    assert_eq!(source.key(), ("studio", "demo-api"));
    assert_eq!(source.activity.as_ref().unwrap().approvals, 1);
    assert_eq!(crate::work::status_label(source), "Needs approval");

    s.open_lead(lead.clone());
    s.open_task(worker.clone());
    s.tick(0.6);
    let mut runtime = rune::Runtime::new(s, crate::ui::view, (1350.0, 900.0), rune::Env::new(true, 1.0));
    runtime.frame(0.0);
    let tree = runtime.accessibility_json();
    fn find_button(node: &serde_json::Value) -> Option<&serde_json::Value> {
        if node["name"] == "Review approvals (1)" && node["role"] == "button" {
            return Some(node);
        }
        node["children"].as_array()?.iter().find_map(find_button)
    }
    let button = find_button(&tree).expect("task approval review button in the task pane");
    let key = button["key"].as_str().unwrap();
    assert!(runtime.accessibility_action(key, rune::a11y::Action::Click, None));
    runtime.frame(0.0);
    let s = &runtime.state;
    // The Needs you page, reviewing the task's request.
    assert_eq!(s.shell.page(), crate::features::shell::Page::NeedsYou);
    assert_eq!(
        s.needs_you.selected().map(|k| (k.host.clone(), k.id.clone())),
        Some((worker.host.clone(), "demo-worker-consent".into()))
    );
    assert_eq!(s.approvals.review().as_ref().map(|r| r.item().key.id.clone()).as_deref(), Some("demo-worker-consent"));

    // It remembers where it came from, and *Later* goes back there: the lead, the task open (R4).
    assert_eq!(crate::ui::psycho::asks_page::model(s).back.as_deref(), Some("Back to Review API pagination"));
    runtime.state.review_later();
    let s = &runtime.state;
    assert_eq!(s.shell.page(), crate::features::shell::Page::Box);
    assert_eq!(s.selection.selected(), Some(&lead));
    assert_eq!(s.active_task().map(|pane| pane.target().clone()), Some(worker.clone()));
    assert!(s.approvals.review().is_none());
    client.set_worker_approval_pending(false);
    send(&mut runtime.state, 0.7);
    assert_eq!(runtime.state.approvals.count(), 0);
}

#[test]
fn opening_a_lead_restores_layout_and_focuses_the_agent_even_if_it_is_already_selected() {
    let mut s = demo();
    let lead = r("demo-ui");
    s.select(lead.clone());
    settle_terminal(&mut s);
    assert!(!s.task_rail_visible(), "the rail waits to be asked for");
    s.toggle_files();
    s.show_terminal("shell-1");
    s.toggle_focus_mode();
    s.open_work();
    s.open_lead(lead.clone());
    assert!(!s.in_focus_mode() && !s.files.visible());
    assert!(s.task_rail_visible());
    assert!(s.take_agent_focus());
    assert_eq!(s.details.current().unwrap().exec().as_deref(), Some("agent-1"));
    assert_eq!(s.selection.selected(), Some(&lead));
}

#[test]
fn maximizing_hides_the_rail_and_shells_and_restoring_brings_back_what_was_in_front() {
    let mut s = demo();
    s.open_lead(r("demo-ui"));
    settle_terminal(&mut s);
    s.take_agent_focus();
    s.show_terminal("shell-1");
    let shown = |s: &State| s.details.current().unwrap().exec().clone();

    s.toggle_focus_mode();
    assert!(s.agent_alone() && !s.task_rail_visible());
    assert_eq!(shown(&s).as_deref(), Some("agent-1"));
    // A shell brought forward meanwhile still shows.
    s.show_terminal("shell-1");
    assert!(s.in_focus_mode() && !s.agent_alone());
    s.request_agent_focus();

    s.toggle_focus_mode();
    assert!(s.task_rail_visible() && !s.agent_alone());
    assert_eq!(shown(&s).as_deref(), Some("shell-1"));

    // Maximized on one box and restored on another, nothing is brought forward there.
    s.toggle_focus_mode();
    s.select(r("demo-tests"));
    settle_terminal(&mut s);
    let before = shown(&s);
    s.toggle_focus_mode();
    assert_eq!(shown(&s), before);
}

/// *Maximize Agent* hides Files until *Restore agent layout*, with its folder and what it copies.
#[test]
fn maximizing_sets_files_aside_and_restoring_brings_back_its_folder_and_transfer() {
    use rune::{Env, Key, KeyEvent, Mods, Runtime};

    let mut s = demo();
    s.select(r("demo-ui"));
    settle_terminal(&mut s);
    s.toggle_files();
    settle_terminal(&mut s);
    s.load_files("/workspace/discobox/src".into());
    settle_terminal(&mut s);
    s.toggle_files_max();
    s.files.transfer = Some("Uploading…".into());

    let mut rt = Runtime::new(s, crate::ui::view, (1320.0, 850.0), Env::new(true, 1.0));
    rt.on_key = Some(crate::on_key);
    rt.frame(1.0);
    assert!(rt.find("files-header").is_some());
    rt.key(KeyEvent { key: Key::Text("a".into()), mods: Mods { ctrl: true, ..Mods::default() } });
    rt.frame(1.1);
    rt.key(KeyEvent { key: Key::Text("z".into()), mods: Mods::default() });
    rt.frame(1.2);
    settle_terminal(&mut rt.state);
    rt.frame(1.3);
    assert!(rt.state.in_focus_mode());
    assert!(rt.find("files-header").is_none() && rt.state.terminal().is_some(), "only the agent shows");
    assert_eq!(rt.state.files.transfer.as_deref(), Some("Uploading…"), "the transfer goes on");

    let (x, y) = rt.find("box-restore-layout").unwrap();
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(1.4);
    settle_terminal(&mut rt.state);
    let s = &rt.state;
    assert!(!s.in_focus_mode() && s.files.visible() && s.files_cover_terminal(), "Files is as it was");
    assert_eq!(s.files.directory(), "/workspace/discobox/src");
    assert_eq!(s.files.transfer.as_deref(), Some("Uploading…"));
    assert!(!s.files.entries.is_empty());

    // On another box there is nothing to bring back.
    rt.state.files.transfer = None;
    rt.state.toggle_focus_mode();
    rt.state.select(r("demo-tests"));
    settle_terminal(&mut rt.state);
    rt.state.toggle_focus_mode();
    assert!(!rt.state.files.visible());
}

#[test]
fn the_rail_shows_only_beside_the_terminal_of_a_box_with_tasks() {
    let mut s = demo();
    s.select(r("demo-ui"));
    settle_terminal(&mut s);
    s.toggle_task_rail();
    assert!(s.task_rail_visible());

    // Files takes its place, and gives it back.
    s.toggle_files();
    assert!(!s.task_rail_visible());
    s.close_files();
    assert!(s.task_rail_visible());
    s.toggle_files();
    s.toggle_task_rail();
    assert!(s.task_rail_visible() && !s.files.visible(), "asking for tasks closes Files");

    // It follows along to the boxes that have tasks, and to no page.
    s.open_home();
    assert!(!s.task_rail_visible() && !s.has_tasks());
    s.select(r("demo-tests"));
    settle_terminal(&mut s);
    assert!(!s.has_tasks() && !s.task_rail_visible());
    s.toggle_task_rail();
    s.select(r("demo-ui"));
    settle_terminal(&mut s);
    assert!(s.task_rail_visible());

    // An open task closes with its family's box.
    s.open_task(r("demo-api"));
    assert!(s.active_task().is_some());
    s.select(r("demo-tests"));
    settle_terminal(&mut s);
    assert!(s.task_rail.pane().is_none());
}

/// Two quick Escs from an open task close the rail, and neither reaches the lead's running agent.
#[test]
fn escape_twice_closes_the_rail_and_never_reaches_the_leads_agent() {
    use crate::client::attach::Input;
    use crate::features::terminals::Slot;
    use crate::terminal::{Size, Terminal};
    use rune::{Env, Key, KeyEvent, Mods, Runtime, Tx};

    // The app polls every frame, which is when the keyboard goes where it was asked to.
    fn key_then_poll(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
        let taken = crate::on_key(s, ev, tx);
        crate::input::poll(s, s.now, tx);
        taken
    }

    let mut s = live_terminal_fixture();
    s.open_lead(r("demo-ui"));
    settle_terminal(&mut s);
    assert!(s.take_agent_focus());
    let (input, mut lead_input) = Input::channel_for_test();
    let lead = s.terminal_mut_in(Slot::Workspace).expect("the lead is attached");
    *lead = Terminal::live(Size::DEFAULT, Some(input));
    lead.set_writable(true);

    let mut rt = Runtime::new(s, crate::ui::view, (1320.0, 850.0), Env::new(true, 1.0));
    rt.on_key = Some(key_then_poll);
    rt.frame(1.0);
    let (x, y) = rt.find("work.task.demo-api").unwrap();
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(1.1);
    assert!(rt.state.active_task().is_some());

    let focused = |rt: &Runtime<State>| rt.elements().into_iter().find(|e| e.focused).and_then(|e| e.key);
    let escape = |rt: &mut Runtime<State>, at| {
        rt.key(KeyEvent { key: Key::Escape, mods: Mods::default() });
        rt.frame(at);
    };
    escape(&mut rt, 1.2);
    assert!(rt.state.task_rail.pane().is_none() && rt.state.task_rail_visible());
    assert_eq!(focused(&rt).as_deref(), Some("work.task.demo-api"), "the keyboard stays in the rail");
    escape(&mut rt, 1.3);
    assert!(!rt.state.task_rail_visible(), "the second Esc closes the rail");
    assert!(lead_input.try_recv().is_err(), "no Esc reached the lead's agent");
    assert_eq!(focused(&rt).as_deref(), Some(crate::ui::terminal::FOCUS_KEY), "then the agent has it again");
    // With no rail, Esc is the agent's.
    escape(&mut rt, 1.4);
    assert_eq!(lead_input.try_recv().unwrap().as_ref(), b"\x1b");
}

/// Leaving a task, by every way out, leaves the lead attached with the shell that was in front.
#[test]
fn leaving_a_task_keeps_the_lead_attached_with_its_shell_in_front() {
    use crate::features::terminals::Slot;
    use rune::{Env, Key, KeyEvent, Mods, Runtime};

    for way_out in ["task-back", "tasks-close", "box-tasks", "esc"] {
        let mut s = live_terminal_fixture();
        let lead = r("demo-ui");
        s.open_lead(lead.clone());
        settle_terminal(&mut s);
        s.take_agent_focus();
        s.show_terminal("shell-1");
        settle_terminal(&mut s);
        let scope = s.terminal_scope_in(Slot::Workspace).expect("the shell is attached");

        let mut rt = Runtime::new(s, crate::ui::view, (1320.0, 850.0), Env::new(true, 1.0));
        rt.on_key = Some(crate::on_key);
        rt.frame(1.0);
        let press = |rt: &mut Runtime<State>, key: &str, at| {
            let (x, y) = rt.find(key).unwrap_or_else(|| panic!("no {key}"));
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
            rt.frame(at);
        };
        press(&mut rt, "work.task.demo-api", 1.1);
        settle_terminal(&mut rt.state);
        rt.frame(1.2);
        assert!(rt.state.active_task().is_some());
        if way_out == "esc" {
            rt.key(KeyEvent { key: Key::Escape, mods: Mods::default() });
            rt.frame(1.3);
        } else {
            press(&mut rt, way_out, 1.3);
        }
        settle_terminal(&mut rt.state);

        let s = &rt.state;
        assert!(s.task_rail.pane().is_none(), "{way_out}");
        assert_eq!(s.selection.live(), Some(&lead), "{way_out}: the lead is still attached");
        assert!(s.terminal_in(Slot::Workspace).is_some(), "{way_out}");
        assert!(s.terminal_scope_in(Slot::Workspace).as_ref() == Some(&scope), "{way_out}: to the same shell");
    }
}

#[test]
fn start_and_review_act_only_on_the_task_they_were_drawn_for() {
    let mut s = demo();
    s.open_lead(r("demo-ui"));
    settle_terminal(&mut s);
    s.open_task(r("demo-api"));
    s.start_task(&r("demo-tests"));
    s.review_task_approvals(&r("demo-tests"));
    assert!(s.boxes.pending().is_empty() && s.approvals.review().is_none());
    s.close_task_pane();
    s.start_task(&r("demo-api"));
    settle_terminal(&mut s);
    assert!(!s.find_box(&r("demo-api")).unwrap().has_running_runtime(), "the task isn't open any more");
    s.open_task(r("demo-api"));
    s.start_task(&r("demo-api"));
    settle_terminal(&mut s);
    assert!(s.find_box(&r("demo-api")).unwrap().has_running_runtime());
}

#[test]
fn opening_a_running_task_attaches_its_concrete_agent_without_attaching_the_lead() {
    use crate::client::attach::Status;
    use crate::features::task_rail::TerminalPreview;
    use crate::features::terminals::Slot;

    let mut s = live_terminal_fixture();
    let lead = r("demo-ui");
    let child = r("demo-api");
    s.box_action(&child, "start", None);
    settle_terminal(&mut s);
    s.receive_box_link("discobox:///demo-ui");
    settle_terminal(&mut s);
    s.toggle_task_rail();
    s.boxes.put_pending(&child.clone(), "rename");
    s.open_task(child.clone());
    settle_terminal(&mut s);
    assert!(s.terminal_in(Slot::Task).is_none());
    assert!(matches!(s.task_rail.pane().unwrap().terminal(), Some(Ok(TerminalPreview { screen: Some(Ok(_)), .. }))));

    s.boxes.clear_pending();
    settle_terminal(&mut s);

    assert_eq!(s.selection.selected(), Some(&lead));
    assert!(s.terminal_in(Slot::Workspace).is_none());
    assert_eq!(s.terminal_status(Slot::Task), Some(&Status::Connecting));
    assert!(matches!(
        s.task_rail.pane().unwrap().terminal(),
        Some(Ok(TerminalPreview { exec, screen: None })) if exec.id == "agent-1"
    ));

    s.close_task_pane();
    s.take_agent_focus();
    settle_terminal(&mut s);
    assert!(s.terminal_in(Slot::Workspace).is_none());
    assert!(!s.terminals.has_task_pane());
    assert!(s.terminals.cached() == 0);
}

#[test]
fn opening_a_stopped_task_shows_a_saved_screen_and_waits_for_start() {
    use crate::client::attach::Status;
    use crate::features::task_rail::TerminalPreview;
    use crate::features::terminals::Slot;
    use rune::{Env, Runtime};

    let (mut s, client) = live_terminal_fixture_with_prefs(Prefs::default());
    let child = r("demo-api");
    s.receive_box_link("discobox:///demo-ui");
    settle_terminal(&mut s);
    s.toggle_task_rail();
    s.open_task(child.clone());
    settle_terminal(&mut s);
    assert!(matches!(
        s.task_rail.pane().unwrap().terminal(),
        Some(Ok(TerminalPreview { screen: Some(Ok(screen)), .. })) if screen.exited
    ));
    assert!(s.terminal_in(Slot::Task).is_none());
    assert_eq!(client.attach_attempts(), 0);
    assert_eq!(client.operations(&child.id), [Operation::Execs, Operation::Screen]);
    assert!(!s.find_box(&child).unwrap().has_running_runtime());

    let mut rt = Runtime::new(s, crate::ui::view, (1320.0, 850.0), Env::new(true, 1.0));
    rt.frame(1.0);
    let (x, y) = rt.find(&start_key(&rt)).unwrap();
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(1.0);
    settle_terminal(&mut rt.state);
    assert!(client.operations(&child.id).contains(&Operation::BoxAction));
    assert_eq!(rt.state.terminal_status(Slot::Task), Some(&Status::Connecting));
}

#[test]
fn clicking_the_task_terminal_routes_typing_and_terminal_keys_to_the_worker() {
    use crate::client::attach::Input;
    use crate::features::terminals::Slot;
    use crate::terminal::{Size, Terminal};
    use rune::{Env, Key, KeyEvent, Mods, Runtime};

    let mut s = live_terminal_fixture();
    let child = r("demo-api");
    s.box_action(&child, "start", None);
    settle_terminal(&mut s);
    s.open_lead(r("demo-ui"));
    settle_terminal(&mut s);
    s.open_task(child);
    settle_terminal(&mut s);
    let (input, mut worker_input) = Input::channel_for_test();
    let task = s.terminal_mut_in(Slot::Task).unwrap();
    *task = Terminal::live(Size::DEFAULT, Some(input));
    task.set_writable(true);
    // F1 is also an app shortcut. The focused worker should receive its VT sequence.
    s.shortcuts.0.insert(crate::keys::AppAction::Help, "f1".into());

    let mut rt = Runtime::new(s, crate::ui::view, (1320.0, 850.0), Env::new(true, 1.0));
    rt.on_key = Some(crate::on_key);
    rt.frame(1.0);
    let (x, y) = rt.find("task-terminal-vt").unwrap();
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    for (key, expected) in [
        (Key::Text("hello task".into()), &b"hello task"[..]),
        (Key::Enter, &b"\r"[..]),
        (Key::Function(1), &b"\x1bOP"[..]),
    ] {
        rt.key(KeyEvent { key, mods: Mods::default() });
        rt.frame(1.0);
        assert_eq!(worker_input.try_recv().unwrap().as_ref(), expected);
    }
    assert!(!rt.state.commands_open);
    assert_eq!(rt.state.selection.selected(), Some(&r("demo-ui")));
}

#[test]
fn switching_tasks_detaches_the_old_worker_and_hands_off_to_the_workspace() {
    use crate::client::attach::{Event, Status};
    use crate::features::terminals::Slot;

    let mut s = live_terminal_fixture();
    let lead = r("demo-ui");
    let child = r("demo-api");
    let other = r("another-worker");
    s.box_action(&child, "start", None);
    settle_terminal(&mut s);
    let mut second_worker = s.find_box(&child).unwrap().clone();
    second_worker.id = other.id.clone();
    s.edit_host_inventory(&child.host).unwrap().boxes_mut().push(second_worker);
    s.open_lead(lead);
    settle_terminal(&mut s);
    s.open_task(child.clone());
    settle_terminal(&mut s);
    let first_scope = s.terminal_scope_in(Slot::Task).unwrap();

    s.open_task(other.clone());
    assert!(s.terminal_mut_in(Slot::Task).is_none());
    settle_terminal(&mut s);
    assert!(s.terminals.cached() == 0);
    let other_scope = s.terminal_scope_in(Slot::Task).unwrap();
    assert!(first_scope != other_scope);
    s.apply(
        Msg::from(crate::features::terminals::TerminalsMsg::Event {
            scope: other_scope.clone(),
            event: Event::Status(Status::Connected),
        }),
        1.0,
    );

    s.select(other);
    settle_terminal(&mut s);
    assert!(!s.terminals.has_task_pane());
    assert!(s.terminal_scope().as_ref() == Some(&other_scope));
    assert_eq!(s.terminal_status(Slot::Workspace), Some(&Status::Connected));
}
