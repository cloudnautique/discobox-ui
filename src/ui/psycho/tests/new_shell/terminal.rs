use super::*;

fn key(rt: &mut Runtime<State>, key: rune::Key, shift_ctrl: bool) {
    let mut mods = rune::Mods::default();
    if shift_ctrl {
        mods.ctrl = true;
        mods.shift = true;
    }
    rt.key(rune::KeyEvent { key, mods });
    rt.frame(rt.state.now + 0.02);
}

fn typing_runtime(id: &str) -> Runtime<State> {
    let mut rt = runtime(open_box(id));
    rt.on_key = Some(crate::on_key);
    // Clicking the terminal gives it the keyboard.
    let (x, y) = rt.find(crate::ui::terminal::FOCUS_KEY).expect("a terminal");
    rt.pointer_down(x + 4.0, y + 4.0);
    rt.pointer_up(x + 4.0, y + 4.0);
    rt.frame(rt.state.now + 0.02);
    rt
}

/// One click anywhere in the terminal pane, its margin included, gives the terminal the
/// keyboard: no second click, whatever had focus before.
#[test]
fn one_click_in_the_terminal_pane_gives_the_terminal_the_keyboard() {
    let focused = |rt: &Runtime<State>| rt.elements().into_iter().find(|e| e.focused).and_then(|e| e.key);
    let pane = |rt: &Runtime<State>| rect_of(rt, "pane-agent");
    let vt = |rt: &Runtime<State>| rect_of(rt, crate::ui::terminal::FOCUS_KEY);
    let (p, v) = (pane(&typing_runtime("demo-ui")), vt(&typing_runtime("demo-ui")));
    assert!(p[0] < v[0] && p[1] < v[1], "the pane has a margin around the terminal: {p:?} {v:?}");
    // The pane's own corner, its left margin, and the terminal's top-left.
    for (dx, dy) in [(3.0, 3.0), (3.0, v[1] - p[1] + 20.0), (v[0] - p[0] + 3.0, v[1] - p[1] + 3.0)] {
        let mut rt = typing_runtime("demo-ui");
        // Something else has the focus first.
        rt.state.focus_agent_pane();
        let (x, y) = (p[0] + dx, p[1] + dy);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(rt.state.now + 0.02);
        assert_eq!(
            focused(&rt).as_deref(),
            Some(crate::ui::terminal::FOCUS_KEY),
            "one click at +({dx}, {dy}) in the pane focuses the terminal"
        );
    }
}

/// The box header drags the window (macOS has no titlebar below the traffic lights), and a
/// double press on it does not zoom; its controls keep their presses (act 4, `window_drag_only`).
#[test]
fn the_box_header_drags_the_window_without_taking_its_controls_presses() {
    use rune::TitlebarAction;
    let mut rt = runtime(open_box("demo-ui"));
    rt.frame(0.5);
    let _ = rt.take_titlebar_action();
    // A bare part of the header: between the tabs and the pill bar.
    let (x, y) = (595.0, 26.0);
    rt.pointer_down(x, y);
    rt.pointer_move(x + 20.0, y);
    assert_eq!(rt.take_titlebar_action(), Some(TitlebarAction::Drag), "dragging the header moves the window");
    rt.pointer_up(x + 20.0, y);
    // Two quick presses: no zoom or minimise.
    for _ in 0..2 {
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
    }
    assert_ne!(rt.take_titlebar_action(), Some(TitlebarAction::DoubleClick), "a double press must not zoom");
    // A tab keeps its press: it switches the tab and does not start a drag.
    rt.frame(rt.state.now + 0.5);
    let (tx, ty) = rt.find("box-tab-Files").expect("the Files tab");
    let _ = rt.take_titlebar_action();
    rt.pointer_down(tx, ty);
    rt.pointer_move(tx + 1.0, ty);
    rt.pointer_up(tx, ty);
    assert_eq!(rt.take_titlebar_action(), None, "a press on a control is not a window drag");
    rt.frame(rt.state.now + 0.02);
    assert!(rt.state.files.visible(), "the press reached the tab");
}

/// Losing and regaining the window's focus (Cmd+Tab, a click on another app) leaves the
/// terminal as the focused element, so the activating click and the next key reach it.
#[test]
fn window_activation_leaves_the_terminal_focused() {
    let mut rt = typing_runtime("demo-ui");
    for focused in [false, true] {
        rt.state.set_window_focus(focused);
        rt.frame(rt.state.now + 0.02);
    }
    let key = rt.elements().into_iter().find(|e| e.focused).and_then(|e| e.key);
    assert_eq!(key.as_deref(), Some(crate::ui::terminal::FOCUS_KEY));
}

#[test]
fn typing_in_the_terminal_tucks_a_floating_panel_but_not_a_docked_one() {
    let mut rt = typing_runtime("demo-ui");
    rt.state.open_panel(PanelTab::Overview);
    rt.frame(rt.state.now + 0.02);
    key(&mut rt, rune::Key::Text("a".into()), false);
    assert!(!rt.state.shell.panel().open(), "a typed key tucks the floating panel");

    let mut rt = typing_runtime("demo-ui");
    rt.state.dock_panel(true);
    rt.frame(rt.state.now + 0.02);
    key(&mut rt, rune::Key::Text("a".into()), false);
    assert!(rt.state.prefs.panel_docked && rt.state.panel_showing(), "typing doesn't tuck a docked panel");
}

#[cfg(not(target_os = "macos"))]
#[test]
fn the_chord_toggles_the_panel_and_never_reaches_the_terminal() {
    let mut rt = typing_runtime("demo-ui");
    key(&mut rt, rune::Key::Text("i".into()), true);
    assert!(rt.state.shell.panel().open(), "Ctrl+Shift+I opens it");
    key(&mut rt, rune::Key::Text("i".into()), true);
    assert!(!rt.state.shell.panel().open(), "and tucks it");
}

/// Selecting a box only reads it: no attach, no new terminal, no tool, no box action, and no
/// request to a service or file route, whatever tab, panel or dock is showing. The reads the
/// app makes of a stopped or sleeping box are its inventory row, its terminals and its saved
/// screen (the Classic behaviour: a saved screen is shown read-only, and Start is explicit).
#[test]
fn selecting_a_stopped_or_sleeping_box_sends_nothing_that_starts_or_attaches() {
    use crate::client::Operation;
    use crate::features::shell::PanelTab;
    for (label, state, display) in
        [("stopped", "stopped", "stopped"), ("sleeping", "sleeping", "running"), ("idle", "idle", "stopped")]
    {
        for (interactive, docked, tab) in [
            (true, false, None),
            (false, false, None),
            (true, true, Some(PanelTab::Overview)),
            (true, false, Some(PanelTab::Services)),
            (true, false, Some(PanelTab::Workers)),
            (true, false, Some(PanelTab::Activity)),
        ] {
            let mut s = shell();
            let server = std::sync::Arc::new(Server {
                extra: Vec::new(),
                demo: crate::client::DemoClient::new(true),
                asked: Default::default(),
                fail_meta: false.into(),
                demo_ui_is: Some((state, display)),
                fail_once: Default::default(),
            });
            *s.hosts[0].client_mut() = server.clone();
            for b in s.hosts[0].boxes_mut() {
                if b.id == "demo-ui" {
                    b.runtime.runtime_state = Some(state.into());
                    b.runtime.display_state = Some(display.into());
                }
            }
            let target = BoxRef::new("demo", "demo-ui");
            assert!(!s.find_box(&target).unwrap().has_running_runtime(), "{label} isn’t running");
            s.dock_panel(docked);
            if interactive {
                s.select(target.clone());
            } else {
                s.select_preview(target.clone());
            }
            if let Some(tab) = tab {
                s.open_panel(tab);
            }
            s.set_manager_tab(ManagerTab::Terminal);
            for t in 0..14 {
                s.tick(100.0 + f64::from(t) * 4.0);
            }
            let mut rt = runtime(s);
            rt.frame(1.0);
            let s = &mut rt.state;
            assert_eq!(s.selection.live(), None, "{label}: no live terminal");
            assert!(s.terminal().is_none(), "{label}: nothing attached");
            assert!(s.boxes.pending().is_empty(), "{label}: no action pending");
            for r in server.asked.lock().unwrap().iter().filter(|r| r.sandbox_id.as_deref() == Some("demo-ui")) {
                assert!(
                    !matches!(
                        r.operation,
                        Operation::NewShell
                            | Operation::NewAgent
                            | Operation::OpenTool
                            | Operation::BoxAction
                            | Operation::Services
                            | Operation::Files
                            | Operation::CreateBox
                            | Operation::CloseShell
                            | Operation::CloseTerminal
                    ),
                    "{label} ({interactive}/{docked}/{tab:?}): {:?} was sent on select: {}",
                    r.operation,
                    serde_json::to_string(r).unwrap_or_default()
                );
            }
        }
    }
}

#[test]
fn clicking_a_running_box_puts_the_keyboard_in_its_terminal_docked_or_not() {
    let mut s = shell();
    assert!(!s.prefs.panel_docked);
    s.select(BoxRef::new("demo", "demo-ui"));
    assert!(s.find_box(&BoxRef::new("demo", "demo-ui")).unwrap().has_running_runtime());
    assert_eq!(s.task_rail.agent_focus().cloned(), s.selection.selected().cloned(), "a running box takes the keyboard");
    let mut s = shell();
    s.select(BoxRef::new("demo", "demo-api"));
    assert!(!s.find_box(&BoxRef::new("demo", "demo-api")).unwrap().has_running_runtime());
    assert_eq!(s.task_rail.agent_focus().cloned(), None, "a stopped box has no terminal to focus");
}

#[test]
fn docked_follows_you_to_a_worker_and_back_to_its_managers_terminal() {
    let mut rt = runtime(open_box("demo-manager"));
    rt.state.dock_panel(true);
    rt.state.set_manager_tab(ManagerTab::Overview);
    rt.state.select(BoxRef::new("demo", "demo-worker-triage"));
    assert!(rt.state.panel_showing(), "docking is window-wide");
    rt.state.select(BoxRef::new("demo", "demo-manager"));
    assert!(rt.state.prefs.panel_docked && rt.state.panel_showing());
    assert_eq!(rt.state.manager_tab(), ManagerTab::Terminal, "a docked manager opens on its Terminal");
    assert_eq!(
        rt.state.task_rail.agent_focus().cloned(),
        rt.state.selection.selected().cloned(),
        "with the keyboard in the terminal"
    );
}

#[test]
fn the_panel_needs_a_box_and_the_new_shell() {
    let mut s = open_box("demo-ui");
    s.open_home();
    s.open_panel(PanelTab::Overview);
    s.toggle_panel();
    assert!(!s.panel_showing() && !s.shell.panel().open());
    let mut classic = open_box("demo-ui");
    classic.shell.force_layout(true, false);
    classic.open_panel(PanelTab::Overview);
    assert!(!classic.panel_showing());
}
