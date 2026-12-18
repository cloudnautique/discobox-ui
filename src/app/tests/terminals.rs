use super::*;

#[test]
fn effects_open_pages_attach_and_clear_the_selection_in_order() {
    use crate::cx::Effect;
    let mut s = demo();
    let target = BoxRef::new("local", "demo-ui");
    {
        let mut cx = crate::cx!(s);
        cx.emit(Effect::SelectBox(target.clone()));
        cx.emit(Effect::OpenPage(crate::features::shell::Page::Box));
        cx.emit(Effect::AttachTerminal(target.clone()));
    }
    s.settle();
    assert_eq!(
        (s.selection.selected().cloned(), s.shell.page()),
        (Some(target.clone()), crate::features::shell::Page::Box)
    );
    assert_eq!(s.selection.live().cloned(), Some(target));
    assert!(s.view().page() == crate::features::shell::Page::Box && s.view().selected.is_some());
    {
        let mut cx = crate::cx!(s);
        cx.emit(Effect::Deselect);
    }
    s.settle();
    assert!(s.selection.selected().is_none() && s.selection.live().is_none());
}

#[test]
fn shell_companions_open_split_rename_and_close_in_demo() {
    let mut s = demo();
    s.select(r("demo-ui"));
    for _ in 0..3 {
        s.tick(0.0);
    }
    s.toggle_shells();
    s.new_shell(true);
    s.new_shell(true);
    for _ in 0..5 {
        s.tick(1.0);
    }
    assert_eq!(s.shell_layout().unwrap().visible(), ["shell-1", "shell-2"]);
    s.shell_orientation(true);
    assert!(s.shell_layout().unwrap().side_by_side());
    assert_eq!(s.details.current().unwrap().execs().iter().filter(|e| e.is_shell()).count(), 2);
    assert!(s.details.current().unwrap().previews()["agent-1"].screen.is_some());
    s.move_shell_pane(1);
    assert_eq!(s.details.current().unwrap().exec().as_deref(), Some("agent-1"));
    assert_eq!(s.shell_layout().unwrap().visible(), ["shell-1", "shell-2"]);

    s.request_shell_rename("shell-2");
    let Some(crate::features::shells::ShellDialog::Rename { name, .. }) = s.shells.dialog_mut() else {
        panic!("rename dialog")
    };
    **name = TextEdit::new(" Build logs ");
    s.confirm_shell_rename();
    let shell = s.details.current().unwrap().execs().iter().find(|e| e.id == "shell-2").unwrap();
    assert_eq!(s.shell_title(shell), "Build logs");

    s.request_shell_close("agent-1");
    assert!(s.shells.dialog().is_none());
    s.request_shell_close("shell-2");
    let Some(crate::features::shells::ShellDialog::Close { forget, .. }) = s.shells.dialog_mut() else {
        panic!("close dialog")
    };
    *forget = true;
    s.confirm_shell_close();
    for _ in 0..5 {
        s.tick(2.0);
    }
    assert!(!s.prefs.confirm_shell_close);
    assert_eq!(s.shell_layout().unwrap().visible(), ["shell-1"]);
    assert!(!s.details.current().unwrap().execs().iter().any(|e| e.id == "shell-2"));

    s.hide_shells();
    assert!(s.shell_layout().unwrap().visible().is_empty());
    s.toggle_shells();
    assert_eq!(s.shell_layout().unwrap().visible(), ["shell-1"]);
}

#[test]
fn a_snapshot_pane_becomes_the_live_terminal_when_it_is_clicked() {
    let mut s = demo();
    s.select(r("demo-ui"));
    for _ in 0..3 {
        s.tick(0.0);
    }
    s.toggle_shells();
    s.new_shell(true);
    for _ in 0..5 {
        s.tick(1.0);
    }
    let shown = |s: &State| s.details.current().unwrap().exec().clone().unwrap();
    assert!(shown(&s).starts_with("shell-"), "a shell is live: {}", shown(&s));
    s.bring_pane_forward("agent-1");
    assert_eq!(shown(&s), "agent-1", "the agent's snapshot was clicked");
    let shell = s.details.current().unwrap().execs().iter().find(|e| e.is_shell()).unwrap().id.clone();
    s.bring_pane_forward(&shell);
    assert_eq!(shown(&s), shell, "and a shell's snapshot the same");
    assert!(s.take_terminal_focus(), "a click asks for the keyboard too, once");
    assert!(!s.take_terminal_focus());
    s.bring_pane_forward("nope");
    assert_eq!(shown(&s), shell, "an unknown pane changes nothing");
    assert!(!s.take_terminal_focus(), "and asks for nothing");
    s.bring_pane_forward(&shell);
    assert!(s.take_terminal_focus(), "clicking the pane that is already live still gives it the keyboard");
}

#[test]
fn a_stopped_box_can_show_a_saved_shell_without_starting() {
    let mut s = demo();
    s.select(r("demo-api"));
    for _ in 0..4 {
        s.tick(0.0);
    }
    s.toggle_shells();
    s.new_shell(false);
    s.request_shell_close("shell-1");
    for _ in 0..3 {
        s.tick(1.0);
    }
    assert!(s.shells.dialog().is_none());
    assert_eq!(s.shell_layout().unwrap().visible(), ["shell-1"]);
    assert!(s.details.current().unwrap().screen.as_ref().unwrap().exited);
    assert_eq!(s.selected_box().unwrap().1.lifecycle(), Lifecycle::Stopped);
}

#[test]
fn link_lookups_do_not_connect_to_an_unconfigured_host() {
    let mut s = demo();
    s.receive_box_link("discobox://unconfigured.example/demo-ui");
    s.tick(1.0);
    assert!(s.editor.link_error.as_deref().unwrap().contains("not connected"));
    assert_eq!(s.hosts.len(), 1);
}

#[test]
fn forwards_follow_the_workspace_and_drop_when_the_box_stops() {
    let mut s = demo();
    s.select(r("demo-ui"));
    for _ in 0..3 {
        s.tick(0.0);
    }
    assert!(s.services.workspace().ports().any(|f| f.report.port == 5173));
    assert!(s.services.workspace().rows().iter().any(|row| row.id == "web"));
    s.toggle_inspector();
    s.tick(0.0);
    assert!(s.services.workspace().ports().any(|f| f.report.port == 5173));
    s.box_action(&r("demo-ui"), "stop", None);
    for _ in 0..3 {
        s.tick(2.0);
    }
    assert_eq!(s.services.workspace().ports().count(), 0);
}

#[test]
fn selecting_a_box_reads_its_terminals_and_the_agent_screen() {
    let mut s = demo();
    s.select(r("demo-ui"));
    for _ in 0..4 {
        s.tick(1.0);
    }
    let d = s.details.current().unwrap();
    assert_eq!(d.terminals().iter().map(|e| e.title()).collect::<Vec<_>>(), vec!["Agent", "bash"]);
    assert_eq!(d.exec().as_deref(), Some("agent-1"));
    assert!(d.screen.as_ref().unwrap().lines[0].contains("Claude Code"));
    s.cycle_terminal(1);
    s.tick(1.0);
    assert!(s.details.current().unwrap().screen.as_ref().unwrap().lines.iter().any(|l| l.contains("git status")));
}

#[test]
fn the_demo_terminal_follows_the_selected_running_exec() {
    let mut s = demo();
    s.select(r("demo-ui"));
    for _ in 0..4 {
        s.tick(1.0);
    }
    let terminal = s.terminal_mut().unwrap();
    terminal.paste("one line");
    terminal.select_all();
    assert!(terminal.selected_text().unwrap().contains("one line"));
    s.cycle_terminal(1);
    s.tick(1.0);
    let terminal = s.terminal_mut().unwrap();
    terminal.select_all();
    assert!(!terminal.selected_text().unwrap().contains("one line"));
    s.select(r("demo-api"));
    s.tick(1.0);
    assert!(s.terminal().is_none());
}

#[test]
fn an_attached_pane_keeps_output_across_tab_switches_and_ignores_stale_events() {
    use crate::client::attach::{Event, Status};

    let mut s = demo();
    s.select(r("demo-ui"));
    for _ in 0..4 {
        s.tick(1.0);
    }
    let agent = s.terminal_scope().unwrap();
    s.terminal_scene(Status::Connected);
    s.apply(
        Msg::from(crate::features::terminals::TerminalsMsg::Event {
            scope: agent.clone(),
            event: Event::Output(bytes::Bytes::from_static(b"agent output")),
        }),
        1.0,
    );
    s.cycle_terminal(1);
    s.tick(1.0);
    assert!(s.terminal_scope().as_ref() != Some(&agent));
    s.apply(
        Msg::from(crate::features::terminals::TerminalsMsg::Event {
            scope: agent.clone(),
            event: Event::Status(Status::Disconnected(String::new())),
        }),
        1.0,
    );
    assert!(!s.terminal().unwrap().all_text().contains("agent output"));

    s.cycle_terminal(-1);
    s.tick(1.0);
    assert_eq!(
        s.terminal_status(crate::features::terminals::Slot::Workspace),
        Some(&Status::Disconnected(String::new()))
    );
    assert!(s.previous_terminal(crate::features::terminals::Slot::Workspace).unwrap().contains("agent output"));

    s.connect("local");
    s.tick(1.0);
    s.apply(
        Msg::from(crate::features::terminals::TerminalsMsg::Event {
            scope: agent,
            event: Event::Status(Status::Stalled),
        }),
        1.0,
    );
    assert_ne!(s.terminal_status(crate::features::terminals::Slot::Workspace), Some(&Status::Stalled));
}

#[test]
fn selecting_a_running_box_creates_a_session_without_selecting_one_at_launch() {
    use crate::client::attach::Status;

    let mut s = live_terminal_fixture();
    assert!(s.selection.selected().is_none());
    assert!(!s.terminals.has_workspace_pane());
    s.select(r("demo-ui"));
    settle_terminal(&mut s);
    assert_eq!(s.terminal_status(crate::features::terminals::Slot::Workspace), Some(&Status::Connecting));
    assert!(s.terminal().is_some());
}

#[test]
fn restoring_the_last_running_box_stays_passive_until_the_user_selects_it() {
    let mut prefs = Prefs::default();
    prefs.last_box.insert("local".into(), "demo-ui".into());
    let (mut s, client) = live_terminal_fixture_with_prefs(prefs);
    let target = r("demo-ui");

    // The window opens on Home, which shows no box; a box page restores the saved one.
    assert_eq!(s.selection.selected(), None);
    s.restore_selection("local");
    settle_terminal(&mut s);
    assert_eq!(s.selection.selected(), Some(&target));
    assert!(s.details.current().unwrap().screen.is_some());
    assert!(!s.terminals.has_workspace_pane());
    assert!(s.terminals.cached() == 0);
    assert_eq!(client.attach_attempts(), 0);
    assert!(client.operations("demo-ui").contains(&Operation::Screen));

    s.select(target);
    settle_terminal(&mut s);
    assert!(s.terminal().is_some());
    assert_eq!(client.attach_attempts(), 1);
}

#[test]
fn restoring_a_selection_across_computers_keeps_the_saved_box_passive() {
    let (mut s, first) = live_terminal_fixture_with_prefs(Prefs::default());
    let second = Arc::new(crate::features::terminals::TerminalFixture::new());
    s.hosts.add(Host::new("other", "Second Fixture", "fixture", false, second.clone()));
    s.connect("other");
    settle_terminal(&mut s);

    s.select(r("demo-ui"));
    settle_terminal(&mut s);
    assert_eq!(first.attach_attempts(), 1);

    s.prefs.last_box.insert("other".into(), "demo-ui".into());
    s.set_scope(Some("other".into()));
    settle_terminal(&mut s);
    assert_eq!(s.selection.selected().cloned(), Some(BoxRef::new("other", "demo-ui")));
    assert!(s.details.current().unwrap().screen.is_some());
    assert!(s.terminal().is_none());
    assert_eq!(second.attach_attempts(), 0);

    s.set_scope(Some("local".into()));
    settle_terminal(&mut s);
    assert_eq!(s.selection.selected().cloned(), Some(r("demo-ui")));
    assert!(s.details.current().unwrap().screen.is_some());
    assert!(s.terminal().is_none());
    assert_eq!(first.attach_attempts(), 1);
}

/// Step 2 of onboarding was stuck on "Connecting terminal…": the attach waits for the pane to
/// measure itself, so a pane that is never laid out never attaches.
#[test]
fn the_onboarding_terminal_attaches_like_a_boxs_own() {
    use rune::{Env, Runtime};

    // The desktop recorded this box as its Getting started box, so the page keeps it.
    let mut prefs = Prefs::default();
    prefs.onboarding_box.insert("local".into(), "demo-ui".into());
    let (mut s, client) = live_terminal_fixture_with_prefs(prefs);
    s.open_onboarding_agent(&r("demo-ui"));
    settle_terminal(&mut s);
    let mut rt = Runtime::new(s, crate::ui::view, (1320.0, 850.0), Env::new(true, 1.0));
    for t in 1..4 {
        rt.frame(f64::from(t));
    }
    settle_terminal(&mut rt.state);
    assert_eq!(
        rt.state.shell.page(),
        crate::features::shell::Page::Onboarding(crate::features::onboarding::Step::Agent)
    );
    assert!(client.attach_attempts() > 0, "the attach never started");
}

#[test]
fn switching_running_boxes_keeps_up_to_eight_hidden_sessions_across_computers() {
    use crate::client::attach::{Event, Status};
    use crate::features::terminals::{HIDDEN_SESSION_LIMIT, Slot};

    let mut s = live_terminal_fixture();
    s.hosts.add(Host::new(
        "other",
        "Second Fixture",
        "fixture",
        false,
        Arc::new(crate::features::terminals::TerminalFixture::new()),
    ));
    s.connect("other");
    settle_terminal(&mut s);
    let template = s.hosts[0].find("demo-ui").unwrap().clone();
    let targets: Vec<_> = (0..HIDDEN_SESSION_LIMIT + 2)
        .map(|index| {
            let host = &mut s.hosts[index % 2];
            let mut sandbox = template.clone();
            sandbox.id = format!("running-{index}");
            let target = BoxRef::new(host.id(), &sandbox.id);
            host.boxes_mut().push(sandbox);
            target
        })
        .collect();
    for (index, target) in targets.iter().enumerate() {
        s.select(target.clone());
        settle_terminal(&mut s);
        assert_eq!(s.terminal_status(Slot::Workspace), Some(&Status::Connecting));
        let scope = s.terminal_scope().unwrap();
        s.apply(
            Msg::from(crate::features::terminals::TerminalsMsg::Event {
                scope,
                event: Event::Status(Status::Connected),
            }),
            1.0,
        );
        assert_eq!(s.terminals.cached(), index.min(HIDDEN_SESSION_LIMIT));
    }

    s.select(targets[1].clone());
    settle_terminal(&mut s);
    assert_eq!(s.terminal_status(Slot::Workspace), Some(&Status::Connected));
    assert_eq!(s.terminals.cached(), HIDDEN_SESSION_LIMIT);

    s.select(targets[0].clone());
    settle_terminal(&mut s);
    assert_eq!(s.terminal_status(Slot::Workspace), Some(&Status::Connecting));
    assert_eq!(s.terminals.cached(), HIDDEN_SESSION_LIMIT);
}

#[test]
fn ended_execs_stay_read_only_and_keep_the_saved_screen() {
    let mut s = demo();
    let target = r("demo-ui");
    s.select(target.clone());
    for _ in 0..4 {
        s.tick(1.0);
    }
    assert!(s.terminal().is_some());
    let mut execs = s.details.current().unwrap().execs().clone();
    for exec in &mut execs {
        exec.status = "exited".into();
    }
    s.details.set_screen_lines(vec!["old preview".into()]);
    let details = s.details.current().unwrap();
    s.apply(
        Msg::from(DetailsMsg::Execs {
            target,
            generation: details.generation(),
            revision: details.exec_revision(),
            result: Ok(ExecList { execs, observed_at: None }),
        }),
        1.0,
    );
    s.tick(1.0);
    assert!(s.terminal_mut().is_none());
    let details = s.details.current().unwrap();
    assert!(Details::is_saved_screen(details.screen.as_ref().unwrap(), details.shown()));
    assert!(details.screen.as_ref().unwrap().lines[0].contains("Claude Code"));
}

#[test]
fn a_reconnecting_computer_redraws_once_a_second_not_every_frame() {
    let mut s = demo();
    *s.hosts[0].connection_mut() = Connection::Recovering { error: String::new(), retry_at: 100.0 };
    s.tick(90.0);
    // Same second, nothing else going on: no change to draw.
    assert!(!s.tick(90.2));
    assert!(!s.tick(90.9));
    // The countdown moved on.
    assert!(s.tick(91.1));
    assert!(!s.tick(91.5));
}

#[test]
fn a_box_that_just_started_is_read_every_few_seconds_until_its_harness_runs() {
    let mut s = demo();
    let target = r("demo-ui");
    s.select(target.clone());
    for _ in 0..4 {
        s.tick(1.0);
    }
    let mut execs = s.details.current().unwrap().execs().clone();
    for exec in &mut execs {
        exec.status = "exited".into();
    }
    let answer = |s: &mut State, execs: Vec<Exec>, now: f64| {
        let d = s.details.current().unwrap();
        let msg = Msg::from(DetailsMsg::Execs {
            target: r("demo-ui"),
            generation: d.generation(),
            revision: d.exec_revision(),
            result: Ok(ExecList { execs, observed_at: None }),
        });
        s.apply(msg, now);
    };
    // Not booting (a box that was already running): the idle cadence applies.
    answer(&mut s, execs.clone(), 100.0);
    assert!(s.details.current().unwrap().next_execs() > 100.0 + BOOT_POLL + 1.0);
    // Booting: the harness is still down, so the next read is soon.
    s.details.set_booting_until(100.0 + BOOT_WINDOW);
    answer(&mut s, execs, 101.0);
    assert!(s.details.current().unwrap().next_execs() <= 101.0 + BOOT_POLL + 0.01);
    // Once it runs, back to the idle cadence.
    let running = s.details.current().unwrap().execs().clone();
    let mut up = running;
    for exec in &mut up {
        exec.status = "running".into();
    }
    answer(&mut s, up, 103.0);
    assert!(s.details.current().unwrap().next_execs() > 103.0 + BOOT_POLL + 1.0);
}

#[test]
fn a_terminal_list_that_never_arrives_times_out_with_an_error_and_retry() {
    let mut s = demo();
    s.select(r("demo-ui"));
    s.tick_details(0.0, false);
    s.details.pretend_stuck(0.0);
    assert!(!s.tick_details(EXECS_TIMEOUT - 1.0, false) || s.details.current().unwrap().error().is_none());
    assert!(s.tick_details(EXECS_TIMEOUT + 1.0, false));
    let d = s.details.current().unwrap();
    assert!(
        d.error().as_deref().is_some_and(|e| e.contains("didn\u{2019}t load within 20 seconds")),
        "{:?}",
        d.error()
    );
    assert!(!d.loading_execs());
    s.now = EXECS_TIMEOUT + 2.0;
    s.retry_details();
    let d = s.details.current().unwrap();
    assert!(d.error().is_none(), "Retry clears the error and reads again");
    assert!(d.loading_execs() || d.loaded());
}

#[test]
fn keyboard_navigation_attaches_and_box_links_show_a_preview() {
    use crate::client::attach::Status;
    use crate::features::terminals::Slot;

    let mut s = live_terminal_fixture();
    let running = r("demo-ui");
    let stopped = r("demo-api");
    // ↑/↓ walk the sidebar's rows, which are managers since Act 6: make both of them managers.
    {
        let mut h = s.edit_host_inventory("local").expect("the demo");
        for b in h.boxes_mut().iter_mut().filter(|b| b.id == running.id || b.id == stopped.id) {
            b.meta
                .get_or_insert_with(Default::default)
                .tags
                .get_or_insert_with(Default::default)
                .insert("manager".into(), String::new());
        }
    }
    let order = s.shell_rows();
    let row = |target: &BoxRef| order.iter().position(|entry| entry == target).unwrap() as isize;

    s.select(stopped.clone());
    settle_terminal(&mut s);
    s.select_relative(row(&running) - row(&stopped));
    settle_terminal(&mut s);
    assert_eq!(s.selection.selected(), Some(&running));
    // A manager opens on its chat (Act 6): its terminal attaches when the pane shows it.
    assert!(s.terminal_in(Slot::Workspace).is_none(), "nothing attaches under the chat");
    s.show_manager_in_pane(crate::features::shell::ManagerPaneTab::Terminal);
    settle_terminal(&mut s);
    assert_eq!(s.terminal_status(Slot::Workspace), Some(&Status::Connecting));

    s.select(stopped);
    settle_terminal(&mut s);
    s.receive_box_link("discobox:///demo-ui");
    settle_terminal(&mut s);
    assert_eq!(s.selection.selected(), Some(&running));
    assert!(s.details.current().unwrap().screen.is_some());
    assert!(s.terminal_in(Slot::Workspace).is_none());
}

#[test]
fn local_box_link_uses_the_current_computer_and_does_not_start_a_stopped_box() {
    let mut s = demo();
    s.select(r("demo-ui"));
    s.receive_box_link("discobox:///demo-api");
    s.tick(1.0);
    settle_terminal(&mut s);
    assert!(s.boxes.pending().is_empty());
    assert_eq!(s.selection.selected(), Some(&r("demo-api")));
    assert!(s.details.current().unwrap().screen.is_some());
    assert_eq!(s.selected_box().unwrap().1.lifecycle(), Lifecycle::Stopped);
}

#[test]
fn selecting_a_stopped_box_reads_the_snapshot_without_an_attach_or_action() {
    let (mut s, client) = live_terminal_fixture_with_prefs(Prefs::default());
    s.files.set_visible(true);
    s.select(r("demo-api"));
    settle_terminal(&mut s);
    s.toggle_shells();
    s.new_shell(false);
    s.refresh_services_in(crate::features::services::Slot::Workspace);
    settle_terminal(&mut s);

    assert!(!s.terminals.has_workspace_pane());
    assert!(s.details.current().unwrap().screen.as_ref().unwrap().exited);
    assert!(s.files.identity().is_none());
    assert!(!s.services.workspace().is_available());
    assert!(s.boxes.pending().is_empty());
    assert_eq!(client.attach_attempts(), 0);
    let operations = client.operations("demo-api");
    assert!(operations.contains(&Operation::Screen));
    assert!(operations.iter().all(|op| {
        !matches!(
            op,
            Operation::BoxAction | Operation::NewShell | Operation::Files | Operation::Services | Operation::Sandbox
        )
    }));

    s.toggle_files();
    s.start_selected();
    settle_terminal(&mut s);
    assert!(s.terminal().is_some());
    assert_eq!(client.attach_attempts(), 1);
}

/// The manager's terminal beside the chat never moved from its first frame: the pane's body is
/// a slot, and the pane's model says nothing of the terminal, so what it printed, what you typed
/// and whether it was connected stayed as first drawn.
#[test]
fn the_managers_terminal_beside_the_chat_shows_what_it_is_doing_now() {
    use crate::client::attach::Status;
    let mut s = State::new(vec![crate::hosts::demo()], Default::default());
    crate::scenes::act6_chat::chat_manager(&mut s);
    let mut rt = rune::Runtime::new(s, crate::ui::view, (1320.0, 850.0), rune::Env::new(true, 1.0));
    rt.frame(0.0);
    rt.state.toggle_manager_terminal();
    assert_eq!(
        rt.state.pane_shows(),
        Some(crate::features::shell::PaneShows::Manager(crate::features::shell::ManagerPaneTab::Terminal))
    );
    for at in 1..=4 {
        rt.state.tick(f64::from(at));
    }
    rt.state.terminal_scene(Status::Connecting);
    rt.invalidate();
    rt.frame(rt.state.now + 0.02);
    assert!(rt.a11y_json().contains("Connecting terminal…"));
    rt.state.terminal_scene(Status::Disconnected("The terminal connection closed".into()));
    rt.invalidate();
    rt.frame(rt.state.now + 0.04);
    let a11y = rt.a11y_json();
    for wanted in ["Terminal disconnected", "The terminal connection closed"] {
        assert!(a11y.contains(wanted), "{wanted:?} missing from {a11y}");
    }
    assert!(!a11y.contains("Connecting terminal…"), "still connecting in {a11y}");
}
